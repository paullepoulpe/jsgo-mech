package com.google.javascript.jscomp;

import com.google.common.collect.ImmutableList;
import com.google.common.collect.ImmutableSet;
import com.google.javascript.jscomp.parsing.Config;
import com.google.javascript.jscomp.parsing.ParserRunner;
import com.google.javascript.rhino.ErrorReporter;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.Outcome;
import com.google.javascript.rhino.SimpleSourceFile;
import com.google.javascript.rhino.StaticSourceFile;
import com.google.javascript.rhino.Token;
import com.google.javascript.rhino.jstype.EnumType;
import com.google.javascript.rhino.jstype.FunctionType;
import com.google.javascript.rhino.jstype.JSType;
import com.google.javascript.rhino.jstype.JSTypeNative;
import com.google.javascript.rhino.jstype.JSTypeRegistry;
import com.google.javascript.rhino.jstype.JSTypeResolver;
import com.google.javascript.rhino.jstype.ObjectType;
import com.google.javascript.rhino.jstype.TemplateType;
import java.io.BufferedWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * DumpTypes FLAGFILE OUT MOST PAIRS: what the Java type system says of the type expressions in the
 * JSDoc of the --js files, as rust/src/bin/types.rs writes it. The names in them get made up
 * classes, interfaces, records and enums, which the hash of the name chooses. Then come questions
 * to each type, and to random pairs of them. With a number for OUT: only the time, so often.
 */
public final class DumpTypes {
  static JSTypeRegistry registry;
  static TypedScope scope;
  static StringBuilder b = new StringBuilder();
  static final String[] PROPERTIES = {
    "a", "b", "c", "d", "e", "length", "toString", "then", "call", "bind", "apply", "prototype",
  };

  public static void main(String[] args) throws Exception {
    var expressions = new TreeMap<String, Node>();
    var names = new TreeSet<String>();
    var quiet =
        new ErrorReporter() {
          @Override
          public void warning(String message, String source, int line, int column) {}

          @Override
          public void error(String message, String source, int line, int column) {}
        };
    var config =
        ParserRunner.createConfig(
            Config.LanguageMode.ES_NEXT, ImmutableSet.of(), Config.StrictMode.SLOPPY);
    for (String line : Files.readAllLines(Path.of(args[0]))) {
      if (line.startsWith("--js=")) {
        String name = line.substring(5);
        var file = new SimpleSourceFile(name, StaticSourceFile.SourceKind.STRONG);
        var result = ParserRunner.parse(file, Files.readString(Path.of(name)), config, quiet);
        if (result.ast != null) {
          collect(result.ast, expressions, names);
        }
      }
    }
    var reporter =
        new ErrorReporter() {
          @Override
          public void warning(String message, String source, int line, int column) {
            b.append('!');
            text(message);
            b.append('\n');
          }

          @Override
          public void error(String message, String source, int line, int column) {
            throw new AssertionError(message);
          }
        };
    registry = new JSTypeRegistry(reporter, ImmutableSet.of());
    scope = TypedScope.createGlobalScope(new Node(Token.ROOT));
    int most = Integer.parseInt(args[2]);
    int step = Math.max(1, expressions.size() / most);
    var types = new ArrayList<JSType>();
    for (JSTypeNative n : JSTypeNative.values()) {
      types.add(registry.getNativeType(n));
    }
    b.append(expressions.size()).append(" expressions, ").append(names.size()).append(" names\n");
    boolean time = args[1].chars().allMatch(Character::isDigit);
    try (BufferedWriter out =
        time ? new BufferedWriter(java.io.Writer.nullWriter()) : Files.newBufferedWriter(Path.of(args[1]))) {
      // Half of the types are made before the names are declared, half after.
      try (JSTypeResolver.Closer closer = registry.getResolver().openForDefinition()) {
        evaluate(expressions, step * 2, 0, types);
        declare(names, types);
      }
      evaluate(expressions, step * 2, step, types);
      if (time) {
        for (int i = 0; i < Integer.parseInt(args[1]); i++) {
          time(types, Integer.parseInt(args[3]));
        }
        return;
      }
      for (int i = 0; i < types.size(); i++) {
        one(i, types.get(i));
        flush(out);
      }
      int pairs = Integer.parseInt(args[3]);
      long random = 1;
      for (int i = 0; i < pairs; i++) {
        random = random * 6364136223846793005L + 1442695040888963407L;
        int x = (int) ((random >>> 33) % types.size());
        random = random * 6364136223846793005L + 1442695040888963407L;
        int y = (int) ((random >>> 33) % types.size());
        two(x, y, types.get(x), types.get(y));
        flush(out);
      }
      out.append(b);
    }
  }

  static void time(List<JSType> types, int pairs) {
    long start = System.nanoTime();
    long random = 1;
    int yes = 0;
    for (int i = 0; i < pairs; i++) {
      random = random * 6364136223846793005L + 1442695040888963407L;
      JSType s = types.get((int) ((random >>> 33) % types.size()));
      random = random * 6364136223846793005L + 1442695040888963407L;
      JSType t = types.get((int) ((random >>> 33) % types.size()));
      yes += s.equals(t) ? 1 : 0;
      yes += s.isSubtypeOf(t) ? 1 : 0;
      yes += t.isSubtypeOf(s) ? 1 : 0;
      yes += s.canCastTo(t) ? 1 : 0;
      yes += s.getLeastSupertype(t).isUnknownType() ? 1 : 0;
      yes += s.getGreatestSubtype(t).isUnknownType() ? 1 : 0;
    }
    System.out.printf("%.1f ms: %d%n", (System.nanoTime() - start) / 1e6, yes);
  }

  static void flush(BufferedWriter out) throws Exception {
    if (b.length() > 1 << 16) {
      out.append(b);
      out.flush();
      b.setLength(0);
    }
  }

  static void collect(Node n, TreeMap<String, Node> expressions, TreeSet<String> names) {
    for (; n != null; n = n.getNext()) {
      if (n.getJSDocInfo() != null) {
        for (Node t : n.getJSDocInfo().getTypeNodes()) {
          var s = new StringBuilder();
          write(s, t, names);
          expressions.putIfAbsent(s.toString(), t);
        }
      }
      collect(n.getFirstChild(), expressions, names);
    }
  }

  static void write(StringBuilder s, Node n, TreeSet<String> names) {
    s.append(n.getToken());
    if (n.isStringLit() || n.isStringKey() || n.isName()) {
      escape(s, n.getString());
      if (n.isStringLit() && plain(n.getString())) {
        names.add(n.getString());
      }
    }
    s.append('(');
    for (Node c = n.getFirstChild(); c != null; c = c.getNext()) {
      write(s, c, names);
    }
    s.append(')');
  }

  static boolean plain(String s) {
    return !s.isEmpty() && s.chars().allMatch(c -> c < 128 && (Character.isLetterOrDigit(c) || c == '_' || c == '$' || c == '.'));
  }

  static void evaluate(TreeMap<String, Node> expressions, int step, int from, List<JSType> types) {
    int i = 0;
    for (Node n : expressions.values()) {
      if (i++ % step == from) {
        types.add(registry.createTypeFromCommentNode(n, "x", scope));
      }
    }
  }

  static int hash(String s) {
    int h = 7;
    for (int i = 0; i < s.length(); i++) {
      h = h * 31 + s.charAt(i);
    }
    return (h ^ h >>> 15) & 0x7fffffff;
  }

  static void declare(TreeSet<String> names, List<JSType> types) {
    var classes = new ArrayList<FunctionType>();
    var interfaces = new ArrayList<FunctionType>();
    var pool = new ArrayList<JSType>();
    pool.addAll(types.subList(0, 90));
    int step = Math.max(1, types.size() / 200);
    for (int i = 90; i < types.size(); i += step) {
      pool.add(types.get(i));
    }
    int number = 0;
    for (String name : names) {
      int h = hash(name);
      if (number++ > 3000 || registry.getType(null, name) != null) {
        continue;
      }
      int kind = h % 9;
      if (kind == 8) {
        continue;
      }
      if (kind == 7) {
        JSType element = pool.get(h / 9 % 8 == 0 ? h / 72 % pool.size() : h / 72 % 2 == 0 ? 46 : 64);
        EnumType e =
            EnumType.builder(registry).setName(name).setElementType(element).build();
        e.defineElement("A", null);
        e.defineElement("B", null);
        registry.declareType(null, name, e.getElementsType());
        types.add(e);
        continue;
      }
      var keys = new TemplateType[h / 9 % 4 == 0 ? 2 : h / 9 % 4 == 1 ? 1 : 0];
      for (int i = 0; i < keys.length; i++) {
        keys[i] = registry.createTemplateType(i == 0 ? "T" : "U");
      }
      var f = FunctionType.builder(registry).withName(name);
      if (kind < 5) {
        f.forConstructor().withParameters(registry.createParameters(pool.get(h / 36 % pool.size())));
      } else {
        f.forInterface();
      }
      FunctionType c = f.withTemplateKeys(keys).build();
      if (kind == 6) {
        c.setImplicitMatch(true);
      }
      if (kind < 5 && !classes.isEmpty() && h / 5 % 3 != 0) {
        ObjectType base = base(classes, h / 7, keys, pool);
        c.setPrototypeBasedOn(base);
        c.getInstanceType().mergeSupertypeTemplateTypes(base);
      }
      if (!interfaces.isEmpty() && h / 11 % 2 == 0) {
        var list = new ArrayList<ObjectType>();
        list.add(base(interfaces, h / 13, keys, pool));
        if (h / 17 % 3 == 0) {
          list.add(base(interfaces, h / 19, keys, pool));
        }
        if (kind < 5) {
          c.setImplementedInterfaces(ImmutableList.copyOf(list));
        } else {
          c.setExtendedInterfaces(ImmutableList.copyOf(list));
        }
      }
      if (h / 23 % 5 == 0) {
        c.setStruct();
      }
      for (int i = 0; i < h / 29 % 5; i++) {
        JSType type =
            i == 0 && keys.length > 0 ? keys[keys.length - 1] : pool.get((h / 31 + i * 37) % pool.size());
        ObjectType on = i % 3 == 2 ? c.getInstanceType() : c.getPrototype();
        if (h / 41 % 2 == 0) {
          on.defineDeclaredProperty(PROPERTIES[i], type, null);
        } else {
          on.defineInferredProperty(PROPERTIES[i], type, null);
        }
      }
      registry.declareType(null, name, c.getInstanceType());
      (kind < 5 ? classes : interfaces).add(c);
      types.add(c);
      types.add(c.getInstanceType());
      pool.add(c.getInstanceType());
    }
  }

  static ObjectType base(List<FunctionType> of, int h, TemplateType[] keys, List<JSType> pool) {
    ObjectType t = of.get(h % of.size()).getInstanceType();
    int count = t.getTemplateParamCount();
    if (count == 0 || h / 3 % 4 == 0) {
      return t;
    }
    var args = new JSType[count];
    for (int i = 0; i < count; i++) {
      args[i] = i < keys.length ? keys[i] : pool.get((h / 5 + i) % pool.size());
    }
    return registry.createTemplatizedType(t, args);
  }

  static void one(int i, JSType t) {
    b.append(i).append(' ');
    text(t.toString());
    text(t.toAnnotationString(JSType.Nullability.EXPLICIT));
    b.append(' ');
    flag(t.isUnknownType());
    flag(t.isNullable());
    flag(t.isVoidable());
    flag(t.isExplicitlyVoidable());
    flag(t.isObject());
    flag(t.isStruct());
    flag(t.isDict());
    flag(t.isEmptyType());
    flag(t.hasAnyTemplateTypes());
    flag(t.canBeCalled());
    flag(t.isNominalType());
    flag(t.isUnionType());
    flag(t.matchesNumberContext());
    flag(t.matchesStringContext());
    flag(t.matchesSymbolContext());
    flag(t.matchesObjectContext());
    flag(t.loosenTypecheckingDueToForwardReferencedSupertype());
    b.append(' ').append(t.getPossibleToBooleanOutcomes().ordinal());
    b.append(' ').append(t.getTemplateParamCount());
    type(t.restrictByNotNullOrUndefined());
    type(t.restrictByNotUndefined());
    type(t.restrictByNotNull());
    type(t.autobox());
    type(t.getRestrictedTypeGivenOutcome(Outcome.TRUE));
    type(t.getRestrictedTypeGivenOutcome(Outcome.FALSE));
    type(t.collapseUnion());
    for (String p : PROPERTIES) {
      b.append(' ').append(t.getPropertyKind(p, true).ordinal());
      b.append(registry.canPropertyBeDefined(t, p).ordinal());
      type(t.findPropertyType(p));
    }
    b.append('\n');
  }

  static void two(int x, int y, JSType s, JSType t) {
    b.append(x).append(' ').append(y).append(' ');
    flag(s.equals(t));
    flag(s.differsFrom(t));
    flag(s.isSubtypeOf(t));
    flag(t.isSubtypeOf(s));
    flag(s.isSubtypeWithoutStructuralTyping(t));
    flag(s.isSubtypeOf(t, JSType.SubtypingMode.IGNORE_NULL_UNDEFINED));
    flag(s.canCastTo(t));
    flag(s.canTestForShallowEqualityWith(t));
    b.append(' ').append(s.testForEquality(t));
    type(s.getLeastSupertype(t));
    type(s.getGreatestSubtype(t));
    for (var p :
        ImmutableList.of(
            s.getTypesUnderEquality(t),
            s.getTypesUnderInequality(t),
            s.getTypesUnderShallowInequality(t))) {
      type(p.typeA);
      type(p.typeB);
    }
    b.append('\n');
  }

  static void flag(boolean f) {
    b.append(f ? '1' : '0');
  }

  static void type(JSType t) {
    if (t == null) {
      b.append(" -");
    } else {
      text(t.toString());
    }
  }

  static void text(String s) {
    escape(b, s);
  }

  static void escape(StringBuilder b, String s) {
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
