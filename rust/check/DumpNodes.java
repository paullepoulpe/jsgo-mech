package com.google.javascript.rhino;

import com.google.common.collect.ImmutableSet;
import com.google.javascript.jscomp.parsing.Config;
import com.google.javascript.jscomp.parsing.ParserRunner;
import java.io.BufferedWriter;
import java.nio.file.Files;
import java.nio.file.Path;

/**
 * DumpNodes FLAGFILE OUT: the tree the Java parser makes of each --js file, one node a line, as
 * rust/src/bin/dump.rs writes it. A CAST node is left out: it comes from JSDoc.
 */
public final class DumpNodes {
  // By bit: rust/src/node.rs, flag.
  static final Node.Prop[] FLAGS = {
    Node.Prop.IS_PARENTHESIZED, Node.Prop.INCRDECR, Node.Prop.QUOTED, Node.Prop.SYNTHETIC,
    Node.Prop.ADDED_BLOCK, Node.Prop.IS_CONSTANT_NAME, Node.Prop.IS_NAMESPACE, Node.Prop.USE_STRICT,
    Node.Prop.DIRECT_EVAL, Node.Prop.FREE_CALL, Node.Prop.STATIC_MEMBER, Node.Prop.GENERATOR_FN,
    Node.Prop.ARROW_FN, Node.Prop.ASYNC_FN, Node.Prop.YIELD_ALL, Node.Prop.EXPORT_DEFAULT,
    Node.Prop.EXPORT_ALL_FROM, Node.Prop.COMPUTED_PROP_METHOD, Node.Prop.COMPUTED_PROP_GETTER,
    Node.Prop.COMPUTED_PROP_SETTER, Node.Prop.GOOG_MODULE, Node.Prop.ES6_MODULE,
    Node.Prop.IS_SHORTHAND_PROPERTY, Node.Prop.START_OF_OPT_CHAIN, Node.Prop.TRAILING_COMMA,
    Node.Prop.PRIVATE_IDENTIFIER,
  };

  static final ImmutableSet<Token> STRINGS =
      ImmutableSet.of(
          Token.NAME, Token.STRINGLIT, Token.GETPROP, Token.OPTCHAIN_GETPROP, Token.STRING_KEY,
          Token.GETTER_DEF, Token.SETTER_DEF, Token.MEMBER_FUNCTION_DEF, Token.MEMBER_FIELD_DEF,
          Token.LABEL_NAME, Token.IMPORT_STAR);

  public static void main(String[] args) throws Exception {
    var config =
        ParserRunner.createConfig(
            Config.LanguageMode.ES_NEXT, ImmutableSet.of(), Config.StrictMode.SLOPPY);
    try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[1]))) {
      for (String line : Files.readAllLines(Path.of(args[0]))) {
        if (line.startsWith("--js=")) {
          String name = line.substring(5);
          var file = new SimpleSourceFile(name, StaticSourceFile.SourceKind.STRONG);
          var result =
              ParserRunner.parse(
                  file, Files.readString(Path.of(name)), config, ErrorReporter.NULL_INSTANCE);
          out.write("== " + name + "\n");
          if (result.ast == null) {
            out.write("error\n");
            continue;
          }
          var b = new StringBuilder();
          int depth = 0;
          Node n = result.ast;
          while (true) {
            if (n.getToken() != Token.CAST) {
              write(b, n, depth);
            }
            if (n.getFirstChild() != null) {
              depth += n.getToken() == Token.CAST ? 0 : 1;
              n = n.getFirstChild();
              continue;
            }
            while (n != result.ast && n.getNext() == null) {
              n = n.getParent();
              depth -= n.getToken() == Token.CAST ? 0 : 1;
            }
            if (n == result.ast) {
              break;
            }
            n = n.getNext();
          }
          out.append(b);
        }
      }
    }
  }

  static void write(StringBuilder b, Node n, int depth) {
    int flags = 0;
    for (int i = 0; i < FLAGS.length; i++) {
      flags |= n.getBooleanProp(FLAGS[i]) ? 1 << i : 0;
    }
    b.append(depth).append(' ').append(n.getToken()).append(' ').append(n.getLineno()).append(':');
    b.append(n.getCharno()).append(' ').append(n.getLength()).append(' ');
    b.append(Integer.toHexString(flags));
    if (n.getToken() == Token.NUMBER) {
      b.append(' ').append(Long.toHexString(Double.doubleToLongBits(n.getDouble())));
    } else if (n.getToken() == Token.BIGINT) {
      b.append(' ').append(n.getBigInt());
    } else if (n.getToken() == Token.TEMPLATELIT_STRING) {
      text(b, n.getRawString());
      text(b, n.getCookedString() == null ? "<invalid>" : n.getCookedString());
    } else if (STRINGS.contains(n.getToken())) {
      text(b, n.getString());
    }
    b.append('\n');
  }

  static void text(StringBuilder b, String s) {
    b.append(" '");
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      if (c >= ' ' && c < 127 && c != '\\') {
        b.append(c);
      } else {
        b.append(String.format("\\%04x", (int) c));
      }
    }
    b.append('\'');
  }
}
