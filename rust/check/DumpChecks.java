package com.google.javascript.jscomp;

import com.google.javascript.rhino.Node;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;
import java.util.function.Function;

/**
 * DumpChecks FLAGFILE OUT EXTERNS: the warnings of the checks before the types, each once and
 * sorted as the compiler does, and what the checks leave for the passes after them, as
 * rust/src/bin/checks.rs writes it. With a number for OUT: only the time, so often.
 */
public final class DumpChecks {
  static final Map<String, Integer> files = new HashMap<>();
  static final List<JSError> errors = new ArrayList<>();

  static final class Quiet extends Compiler {
    @Override
    public void report(JSError e) {
      errors.add(e);
    }
  }

  static String place(Node n) {
    return files.get(n.getSourceFileName()) + ":" + n.getLineno() + ":" + n.getCharno();
  }

  /** Without the nodes and files that Java prints in it. */
  static String text(JSError e) {
    String s = e.getDescription().replaceFirst("(?s)\\.? \\(metadata .*", ".");
    if (e.getType() == ProcessClosurePrimitives.CLASS_NAMESPACE_ERROR) {
      s = s.substring(0, s.length() - 1);
    }
    return s.replaceFirst("(?s)(argument should be a name or qualified name), not .*", "$1");
  }

  static void preserved(Node n, StringBuilder b) {
    if (n.isCall() && n.getFirstChild().matchesName("JSCOMPILER_PRESERVE")) {
      b.append("preserved ").append(place(n)).append('\n');
    }
    for (Node c = n.getFirstChild(); c != null; c = c.getNext()) {
      preserved(c, b);
    }
  }

  public static void main(String[] args) throws Exception {
    Path dir = Path.of(args[2]);
    Files.createDirectories(dir);
    var names = new ArrayList<String>();
    for (SourceFile f :
        AbstractCommandLineRunner.getBuiltinExterns(CompilerOptions.Environment.BROWSER)) {
      Path p = dir.resolve(names.size() + ".js");
      Files.writeString(p, f.getCode());
      names.add(p.toString());
    }
    Files.write(dir.resolve("list"), names);
    int externs = names.size();
    for (String line : Files.readAllLines(Path.of(args[0]))) {
      if (line.startsWith("--js=")) {
        names.add(line.substring(5));
      } else if (line.startsWith("--externs=")) {
        names.add(externs++, line.substring(10));
      }
    }
    var passes = new ArrayList<Map.Entry<String, Function<Compiler, CompilerPass>>>();
    passes.add(Map.entry("gather", GatherGetterAndSetterProperties::new));
    passes.add(Map.entry("checkTypeImportCodeReferences", CheckTypeImportCodeReferences::new));
    passes.add(
        Map.entry("declaredGlobalExternsOnWindow", DeclaredGlobalExternsOnWindow::new));
    passes.add(Map.entry("checkVariableReferences", VariableReferenceCheck::new));
    passes.add(Map.entry("checkVars", VarCheck::new));
    passes.add(Map.entry("checkStrictMode", c -> new StrictModeCheck(c, CheckLevel.ERROR)));
    passes.add(Map.entry("checkSuper", CheckSuper::new));
    passes.add(Map.entry("checkSideEffects", c -> new CheckSideEffects(c, true, true)));
    var regexp = new CheckRegExp[1];
    passes.add(Map.entry("checkRegExp", c -> regexp[0] = new CheckRegExp(c, true, true)));
    passes.add(
        Map.entry(
            "gatherModuleMetadata",
            c -> new GatherModuleMetadata(c, false, com.google.javascript.jscomp.deps.ModuleLoader.ResolutionMode.BROWSER)));
    passes.add(
        Map.entry(
            "checkJsDocAndEs6Modules",
            c ->
                (e, r) -> {
                  new CheckJSDoc(c).process(e, r);
                  new Es6CheckModule(c).process(e, r);
                }));
    passes.add(
        Map.entry(
            "checkGoogRequires", c -> new CheckClosureImports(c, c.getModuleMetadataMap())));
    passes.add(
        Map.entry(
            "closureCheckModule", c -> new ClosureCheckModule(c, c.getModuleMetadataMap())));
    passes.add(Map.entry("closurePrimitives", ProcessClosurePrimitives::new));
    int rounds = args[1].matches("\\d+") ? Integer.parseInt(args[1]) : 0;
    do {
      var in = List.of(new ArrayList<SourceFile>(), new ArrayList<SourceFile>());
      for (int i = 0; i < names.size(); i++) {
        files.put(names.get(i), i);
        in.get(i < externs ? 0 : 1).add(SourceFile.fromFile(names.get(i)));
      }
      var options = new CompilerOptions();
      options.setCodingConvention(new ClosureCodingConvention());
      options.setCheckTypes(true);
      options.setClosurePass(true);
      options.setWarningLevel(
          DiagnosticGroup.forType(VariableReferenceCheck.UNUSED_LOCAL_ASSIGNMENT),
          CheckLevel.WARNING);
      var c = new Quiet();
      c.disableThreads();
      c.init(in.get(0), in.get(1), options);
      c.parse();
      Node externRoot = c.getRoot().getFirstChild();
      Node js = c.getRoot().getLastChild();
      var b = new StringBuilder();
      double sum = 0;
      for (var pass : passes) {
        errors.clear();
        long start = System.nanoTime();
        pass.getValue().apply(c).process(externRoot, js);
        double ms = (System.nanoTime() - start) / 1e6;
        sum += ms;
        if (rounds > 0) {
          System.out.printf("%.1f ms %s, ", ms, pass.getKey());
          continue;
        }
        var lines = new TreeSet<String>();
        for (JSError e : errors) {
          if (e.getType() != CheckRegExp.MALFORMED_REGEXP) {
            String at = files.get(e.getSourceName()) + ":" + e.getLineno() + ":" + e.getCharno();
            lines.add("! " + e.getType().key + " " + at + " " + text(e));
          }
        }
        b.append(pass.getKey()).append('\n');
        lines.forEach(l -> b.append(l).append('\n'));
      }
      if (rounds > 0) {
        System.out.printf("%.1f ms together%n", sum);
        continue;
      }
      var synthesized = new TreeSet<String>();
      Node script = c.getSynthesizedExternsInput().getAstRoot(c);
      for (Node v = script.getFirstChild(); v != null; v = v.getNext()) {
        synthesized.add(
            "synthesized "
                + v.getFirstChild().getString()
                + (v.isSynthesizedUnfulfilledNameDeclaration() ? " used" : ""));
      }
      synthesized.forEach(l -> b.append(l).append('\n'));
      for (Node s = externRoot.getFirstChild(); s != null; s = s.getNext()) {
        for (Node v = s.getFirstChild(); v != null && s != script; v = v.getNext()) {
          b.append(v.isVar() ? "extern " + place(v) + "\n" : "");
        }
      }
      preserved(js, b);
      var map = c.getModuleMetadataMap();
      for (var m : map.getModulesByPath().values()) {
        if (m.rootNode() != script) {
          b.append("file " + m.moduleType() + " " + place(m.rootNode()) + "\n");
        }
      }
      for (var e : map.getModulesByGoogNamespace().entrySet()) {
        var m = e.getValue();
        b.append("namespace " + e.getKey() + " " + m.moduleType() + " ");
        b.append(place(m.rootNode()) + "\n");
      }
      var accessors = new TreeSet<String>();
      for (var e : c.getAccessorSummary().getAccessors().entrySet()) {
        accessors.add("accessor " + e.getKey() + " " + e.getValue());
      }
      accessors.forEach(l -> b.append(l).append('\n'));
      b.append("regexp ").append(regexp[0].isGlobalRegExpPropertiesUsed()).append('\n');
      var field = Compiler.class.getDeclaredField("forwardDeclaredTypes");
      field.setAccessible(true);
      ((java.util.Set<?>) field.get(c)).forEach(s -> b.append("forward " + s + "\n"));
      int i = 0;
      for (Node root : List.of(externRoot, js)) {
        for (Node s = root.getFirstChild(); s != null; s = s.getNext()) {
          if (s != script) {
            String tree = com.google.javascript.rhino.DumpNodes.text(s);
            var crc = new java.util.zip.CRC32();
            crc.update(tree.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            b.append("tree " + i + " " + Long.toHexString(crc.getValue()) + "\n");
            if (("" + i).equals(System.getenv("TREE"))) {
              Files.writeString(Path.of(args[1] + ".tree"), tree);
            }
            i++;
          }
        }
      }
      Files.writeString(Path.of(args[1]), b);
    } while (--rounds > 0);
  }
}
