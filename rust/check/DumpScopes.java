package com.google.javascript.jscomp;

import com.google.common.collect.ImmutableSet;
import com.google.javascript.jscomp.parsing.Config;
import com.google.javascript.jscomp.parsing.ParserRunner;
import com.google.javascript.rhino.ErrorReporter;
import com.google.javascript.rhino.IR;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.SimpleSourceFile;
import com.google.javascript.rhino.StaticSourceFile;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;

/**
 * DumpScopes FLAGFILE OUT: Closure's variable of every name of the program, as
 * rust/src/bin/scopes.rs writes it. With a number for OUT: only the time, so often.
 */
public final class DumpScopes {
  static final Map<String, Integer> files = new HashMap<>();
  static final StringBuilder b = new StringBuilder();
  static int names;
  static int found;

  static void place(Node n) {
    if (n.getLineno() < 0) {
      b.append('-');
      return;
    }
    b.append(files.get(n.getSourceFileName())).append(':').append(n.getLineno());
    b.append(':').append(n.getCharno());
  }

  static class Dump implements NodeTraversal.ScopedCallback {
    @Override
    public boolean shouldTraverse(NodeTraversal t, Node n, Node parent) {
      return true;
    }

    @Override
    public void enterScope(NodeTraversal t) {
      int start = b.length();
      Scope s = t.getScope(); // can write "again"
      String again = b.substring(start);
      b.setLength(start);
      b.append(again).append("scope ").append(s.getRootNode().getToken()).append(' ');
      place(s.getRootNode());
      for (Var v : s.getVarIterable()) {
        b.append(' ').append(v.getName()).append(' ');
        if (!v.isImplicitGoogNamespace()) {
          place(v.getNode());
        }
      }
      b.append('\n');
    }

    @Override
    public void exitScope(NodeTraversal t) {
      b.append("end\n");
    }

    @Override
    public void visit(NodeTraversal t, Node n, Node parent) {
      if (!n.isName() || n.getString().isEmpty()) {
        return;
      }
      b.append(n.getString()).append(' ');
      place(n);
      Var v = t.getScope().getVar(n.getString());
      if (v == null) {
        b.append(" none");
      } else if (v.isImplicitGoogNamespace()) {
        b.append(" goog");
      } else if (v.getNode() == null) {
        b.append(" implicit ");
        place(v.getScope().getRootNode());
      } else {
        b.append(' ');
        place(v.getNode());
      }
      b.append('\n');
    }
  }

  public static void main(String[] args) throws Exception {
    var config =
        ParserRunner.createConfig(
            Config.LanguageMode.ES_NEXT, ImmutableSet.of(), Config.StrictMode.SLOPPY);
    Node js = IR.root();
    Node root = IR.root(IR.root(), js);
    for (String line : Files.readAllLines(Path.of(args[0]))) {
      if (line.startsWith("--js=")) {
        String name = line.substring(5);
        files.put(name, files.size());
        var file = new SimpleSourceFile(name, StaticSourceFile.SourceKind.STRONG);
        String text = Files.readString(Path.of(name));
        js.addChildToBack(
            ParserRunner.parse(file, text, config, ErrorReporter.NULL_INSTANCE).ast);
      }
    }
    var compiler = new Compiler();
    compiler.initOptions(new CompilerOptions());
    if (args[1].matches("\\d+")) {
      for (int i = Integer.parseInt(args[1]); i > 0; i--) {
        names = 0;
        found = 0;
        long start = System.nanoTime();
        NodeTraversal.traverse(
            compiler,
            root,
            new NodeTraversal.AbstractPostOrderCallback() {
              @Override
              public void visit(NodeTraversal t, Node n, Node parent) {
                if (n.isName() && !n.getString().isEmpty()) {
                  names++;
                  found += t.getScope().getVar(n.getString()) != null ? 1 : 0;
                }
              }
            });
        double ms = (System.nanoTime() - start) / 1e6;
        System.out.printf("%.1f ms: %d names, %d found%n", ms, names, found);
      }
      return;
    }
    var again =
        new SyntacticScopeCreator(
            compiler,
            (s, name, n, input) -> {
              b.append("again ");
              place(n);
              b.append('\n');
            });
    NodeTraversal.builder()
        .setCompiler(compiler)
        .setCallback(new Dump())
        .setScopeCreator(again)
        .traverse(root);
    Files.writeString(Path.of(args[1]), b);
  }
}
