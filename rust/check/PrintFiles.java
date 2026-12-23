package com.google.javascript.jscomp;

import com.google.common.collect.ImmutableSet;
import com.google.javascript.jscomp.parsing.Config;
import com.google.javascript.jscomp.parsing.ParserRunner;
import com.google.javascript.rhino.ErrorReporter;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.SimpleSourceFile;
import com.google.javascript.rhino.StaticSourceFile;
import java.io.BufferedWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;

/**
 * PrintFiles FLAGFILE OUT LINE_LENGTH LINE_BREAK SINGLE_QUOTES TRUSTED: the source the Java printer
 * makes of the tree of each --js file, as rust/src/bin/printfiles.rs writes it. CAST nodes, which come
 * from JSDoc, are taken out of the tree first.
 */
public final class PrintFiles {
  static final ErrorReporter ERRORS =
      new ErrorReporter() {
        @Override
        public void warning(String message, String sourceName, int line, int column) {}

        @Override
        public void error(String message, String sourceName, int line, int column) {
          System.err.println(sourceName + ":" + line + ":" + column + ": " + message);
        }
      };

  public static void main(String[] args) throws Exception {
    var config =
        ParserRunner.createConfig(
            Config.LanguageMode.ES_NEXT, ImmutableSet.of(), Config.StrictMode.SLOPPY);
    var options = new CompilerOptions();
    options.setLineLengthThreshold(Integer.parseInt(args[2]));
    options.setLineBreak(args[3].equals("true"));
    options.setPreferSingleQuotes(args[4].equals("true"));
    options.setTrustedStrings(args[5].equals("true"));
    try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8)) {
      for (String line : Files.readAllLines(Path.of(args[0]))) {
        if (line.startsWith("--js=")) {
          String name = line.substring(5);
          var file = new SimpleSourceFile(name, StaticSourceFile.SourceKind.STRONG);
          Node n =
              ParserRunner.parse(
                      file, Files.readString(Path.of(name)), config, ERRORS)
                  .ast;
          out.write("== " + name + "\n");
          removeCasts(n);
          out.write(new CodePrinter.Builder(n).setCompilerOptions(options).build());
          out.write("\n");
        }
      }
    }
  }

  static void removeCasts(Node n) {
    for (Node c = n.getFirstChild(); c != null; ) {
      if (c.isCast()) {
        Node x = c.removeFirstChild();
        c.replaceWith(x);
        c = x;
      } else {
        removeCasts(c);
        c = c.getNext();
      }
    }
  }
}
