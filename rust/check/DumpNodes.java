package com.google.javascript.rhino;

import com.google.common.collect.ImmutableSet;
import com.google.javascript.jscomp.colors.Color;
import com.google.javascript.jscomp.parsing.Config;
import com.google.javascript.jscomp.parsing.ParserRunner;
import java.io.BufferedWriter;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Collection;
import java.util.Map;

/**
 * DumpNodes FLAGFILE OUT: the tree the Java parser makes of each --js file, one node a line, as
 * rust/src/bin/dump.rs writes it. After a node with JSDoc come its bits, its properties and the
 * trees of its types; after the tree, the warnings.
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
          var problems = new StringBuilder();
          var errors =
              new ErrorReporter() {
                @Override
                public void warning(String message, String source, int line, int column) {
                  problems.append("! ").append(line).append(':').append(column);
                  text(problems, message);
                  problems.append('\n');
                }

                @Override
                public void error(String message, String source, int line, int column) {}
              };
          var result = ParserRunner.parse(file, Files.readString(Path.of(name)), config, errors);
          out.write("== " + name + "\n");
          if (result.ast == null) {
            out.write("error\n");
            continue;
          }
          var b = new StringBuilder();
          tree(b, result.ast, 0);
          b.append(problems);
          out.append(b);
        }
      }
    }
  }

  public static String text(Node root) {
    var b = new StringBuilder();
    tree(b, root, 0);
    return b.toString();
  }

  /** After ConvertTypesToColors: the types in comments say nothing, and nodes have colors. */
  public static java.util.function.Consumer<Color> colors;

  public static void tree(StringBuilder b, Node root) {
    tree(b, root, 0);
  }

  static void tree(StringBuilder b, Node root, int depth) {
    Node n = root;
    while (true) {
      write(b, n, depth);
      if (n.getJSDocInfo() != null) {
        doc(b, n.getJSDocInfo());
      }
      if (n.getFirstChild() != null) {
        depth++;
        n = n.getFirstChild();
        continue;
      }
      while (n != root && n.getNext() == null) {
        n = n.getParent();
        depth--;
      }
      if (n == root) {
        return;
      }
      n = n.getNext();
    }
  }

  static long field(JSDocInfo info, String name) {
    try {
      Field f = JSDocInfo.class.getDeclaredField(name);
      f.setAccessible(true);
      return f.getLong(info);
    } catch (ReflectiveOperationException e) {
      throw new AssertionError(e);
    }
  }

  public static String bits(JSDocInfo info) {
    return Long.toHexString(field(info, "propertyBits"));
  }

  static void doc(StringBuilder b, JSDocInfo info) {
    long keys = field(info, "propertyKeysBitset");
    b.append("* ").append(Long.toHexString(field(info, "propertyBits"))).append('\n');
    int i = 0;
    for (int key = 0; key < 64; key++) {
      if ((keys >> key & 1) != 0) {
        b.append("* ").append(key);
        value(b, info.getPropertyValueByIndex(i++));
        b.append('\n');
      }
    }
  }

  static void value(StringBuilder b, Object v) {
    if (v == null || colors != null && v instanceof JSTypeExpression) {
      b.append(" none");
    } else if (colors != null && v instanceof String s && s.startsWith("{!")) {
      b.append(" ''");
    } else if (v instanceof JSTypeExpression t) {
      value(b, t.getRoot());
    } else if (v instanceof Node n) {
      b.append(" {\n");
      tree(b, n, 0);
      b.append('}');
    } else if (v instanceof String s) {
      text(b, s);
    } else if (v instanceof Enum<?> e) {
      b.append(' ').append(e.ordinal());
    } else if (v instanceof Map<?, ?> m) {
      for (var e : m.entrySet()) {
        value(b, e.getKey());
        value(b, e.getValue());
      }
    } else {
      b.append(" [");
      for (Object o : (Collection<?>) v) {
        value(b, o);
      }
      b.append(']');
    }
  }

  static void write(StringBuilder b, Node n, int depth) {
    int flags = 0;
    for (int i = 0; i < FLAGS.length; i++) {
      flags |= n.getBooleanProp(FLAGS[i]) ? 1 << i : 0;
    }
    flags |= colors != null && n.isColorFromTypeCast() ? 1 << 29 : 0;
    flags |= n.isUnusedParameter() ? 1 << 30 : 0;
    if (n.isCall() || n.isNew() || n.isOptChainCall() || n.isTaggedTemplateLit()) {
      flags |= (~n.getSideEffectFlags() & 15) << 11;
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
    if (colors != null && n.getColor() != null) {
      b.append(' ').append(n.getColor().getId());
      colors.accept(n.getColor());
    }
    b.append('\n');
  }

  public static String quoted(String s) {
    var b = new StringBuilder();
    text(b, s);
    return b.toString();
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
