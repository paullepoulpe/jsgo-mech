package com.google.javascript.jscomp;

import com.google.javascript.jscomp.colors.Color;
import com.google.javascript.rhino.DumpNodes;
import com.google.javascript.rhino.Node;
import java.io.BufferedWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.Collection;
import java.util.LinkedHashSet;
import java.util.TreeSet;

/**
 * DumpAfter PASS OUT FLAGS: the compiler with the flags of the command line, which stops after a
 * pass of the optimizations and writes the tree, the colors and the names that it knows, as
 * rust/src/bin/jsgo.rs does. PASS can be name#2 for the second time that it runs.
 */
public final class DumpAfter extends CommandLineRunner {
  static String last;
  static int times = 1;
  static Path out;

  DumpAfter(String[] args) {
    super(args);
  }

  @Override
  protected Compiler createCompiler() {
    return new Compiler(getErrorPrintStream()) {
      @Override
      protected PassConfig createPassConfigInternal() {
        return new PassConfig.PassConfigDelegate(new DefaultPassConfig(getOptions())) {
          @Override
          protected PassListBuilder getOptimizations() {
            var list = new PassListBuilder(options);
            for (PassFactory f : super.getOptimizations().build()) {
              if (last.equals("list")) {
                System.out.println(f.getName() + (f.isRunInFixedPointLoop() ? " *" : ""));
              }
              if (!last.equals("trace") && !f.getName().equals(last)) {
                list.maybeAdd(f);
                continue;
              }
              list.maybeAdd(
                  PassFactory.builder()
                      .setName(f.getName())
                      .setRunInFixedPointLoop(f.isRunInFixedPointLoop())
                      .setInternalFactory(
                          c ->
                              (externs, js) -> {
                                int before = c.getChangeTracker().getChangeStamp();
                                f.create(c).process(externs, js);
                                if (last.equals("trace")) {
                                  boolean changed = c.getChangeTracker().getChangeStamp() != before;
                                  System.out.println(f.getName() + (changed ? " changed" : ""));
                                  return;
                                }
                                if (--times == 0) {
                                  dump(c, externs, js);
                                }
                              })
                      .build());
            }
            return list;
          }
        };
      }
    };
  }

  static void dump(AbstractCompiler c, Node externs, Node js) {
    try (BufferedWriter w = Files.newBufferedWriter(out)) {
      var seen = new LinkedHashSet<Color>();
      DumpNodes.colors = seen::add;
      for (Node root : new Node[] {externs, js}) {
        for (Node s = root.getFirstChild(); s != null; s = s.getNext()) {
          var b = new StringBuilder();
          DumpNodes.tree(b, s);
          w.append(b);
        }
      }
      var queue = new ArrayDeque<Color>(seen);
      while (!queue.isEmpty()) {
        Color x = queue.remove();
        int flags =
            (x.isInvalidating() ? 1 : 0)
                | (x.getPropertiesKeepOriginalName() ? 2 : 0)
                | (x.isConstructor() ? 4 : 0)
                | (x.isClosureAssert() ? 8 : 0);
        w.append("color " + x.getId() + " " + Integer.toHexString(flags));
        if (!x.isUnion()) {
          list(w, "instances", x.getInstanceColors(), seen, queue);
          list(w, "prototypes", x.getPrototypes(), seen, queue);
        }
        // Java has them in the order it met them; nothing depends on that.
        var members = new java.util.ArrayList<Color>(x.getUnionElements());
        members.sort(java.util.Comparator.comparing(m -> m.getId().toString()));
        list(w, "members", members, seen, queue);
        if (!x.isUnion()) {
          var up = c.getColorRegistry().getDisambiguationSupertypes(x);
          list(w, "supertypes", up, seen, queue);
          for (String s : x.getOwnProperties()) {
            w.append(DumpNodes.quoted(s));
          }
        }
        w.append('\n');
      }
      names(w, "define", c.getDefineNames());
      names(w, "exported", c.getExportedNames());
      names(w, "extern", c.getExternProperties());
    } catch (java.io.IOException e) {
      throw new java.io.UncheckedIOException(e);
    }
    Runtime.getRuntime().halt(0);
  }

  static void list(
      BufferedWriter w, String name, Collection<Color> all, LinkedHashSet<Color> seen, ArrayDeque<Color> queue)
      throws java.io.IOException {
    w.append(" " + name);
    for (Color x : all) {
      w.append(" " + x.getId());
      if (seen.add(x)) {
        queue.add(x);
      }
    }
  }

  static void names(BufferedWriter w, String what, Collection<String> all) throws java.io.IOException {
    for (String s : new TreeSet<>(all)) {
      w.append(what + DumpNodes.quoted(s) + "\n");
    }
  }

  public static void main(String[] args) {
    String[] pass = args[0].split("#");
    last = pass[0];
    times = pass.length > 1 ? Integer.parseInt(pass[1]) : 1;
    out = Path.of(args[1]);
    var runner = new DumpAfter(java.util.Arrays.copyOfRange(args, 2, args.length));
    if (runner.shouldRunCompiler()) {
      runner.run();
    }
  }
}
