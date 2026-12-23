package com.google.javascript.jscomp;

import com.google.javascript.jscomp.modules.ModuleMapCreator;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.jstype.FunctionType;
import com.google.javascript.rhino.jstype.JSType;
import com.google.javascript.rhino.jstype.JSTypeNative;
import com.google.javascript.rhino.jstype.ObjectType;
import java.io.BufferedWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;

/**
 * DumpTypedScopes FLAGFILE OUT EXTERNS [infer|check|rewrite]: what TypedScopeCreator makes of the --js files and the
 * built-in externs, as rust/src/bin/typed_scopes.rs writes it. The externs go to the directory
 * EXTERNS, with their names in EXTERNS/list. With "infer": what it is after TypeInference; with "check":
 * after TypeCheck too; with "rewrite": the trees after ClosureRewriteModule and the warnings of the
 * checks after it. With a number for OUT: only the time, so often.
 */
public final class DumpTypedScopes {
  static final Map<String, Integer> files = new HashMap<>();
  static BufferedWriter b;
  static List<JSError> errors;
  static final Map<JSType, String> shown = new IdentityHashMap<>();

  static final class Quiet extends Compiler {
    @Override
    public void report(JSError e) {
      if (errors != null) {
        errors.add(e);
      }
    }
  }

  static void text(String s) throws Exception {
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      if (c >= 0x20 && c < 0x7F && c != '\\') {
        b.append(c);
      } else {
        b.append(String.format("\\%04x", (int) c));
      }
    }
  }

  static void place(Node n) throws Exception {
    if (n == null || n.getLineno() < 0) {
      b.append(" -");
      return;
    }
    b.append(' ').append(String.valueOf(files.get(n.getSourceFileName())));
    b.append(':').append(String.valueOf(n.getLineno()));
    b.append(':').append(String.valueOf(n.getCharno()));
  }

  static void type(JSType t) throws Exception {
    b.append(' ');
    String s = t == null ? "-" : shown.get(t);
    if (s == null) {
      s = t.toString();
      if (s.length() > 300) {
        s = s.substring(0, 200) + " #" + s.hashCode(); // the rest of a long one as a number
      }
      shown.put(t, s);
    }
    text(s);
  }

  static void properties(String what, ObjectType t) throws Exception {
    if (t == null) {
      return;
    }
    b.append("  ").append(what);
    type(t.getImplicitPrototype());
    b.append(t.getJSDocInfo() != null ? " doc\n" : "\n");
    for (String name : new TreeSet<>(t.getOwnPropertyNames())) {
      if (t.isFunctionType() && name.equals("prototype")) {
        continue; // has its own section
      }
      b.append("    ");
      text(name);
      b.append(t.isPropertyTypeInferred(name) ? " ~" : " =");
      type(t.getPropertyType(name));
      place(t.getPropertyNode(name));
      b.append(t.getOwnPropertyJSDocInfo(name) != null ? " doc\n" : "\n");
    }
  }

  static void nodes(Node n) throws Exception {
    JSType t = n.getJSType();
    JSType d = n.getTypedefTypeProp();
    boolean inferredConst = (n.isName() || n.isImportStar()) && n.isInferredConstantVar();
    if (t != null || d != null || inferredConst) {
      b.append(n.getToken().toString());
      place(n);
      type(t);
      if (d != null) {
        b.append(" typedef");
        type(d);
      }
      if (inferredConst) {
        b.append(" const");
      }
      b.append('\n');
    }
    for (Node c = n.getFirstChild(); c != null; c = c.getNext()) {
      nodes(c);
    }
  }

  static Compiler parse(List<SourceFile> externs, List<SourceFile> js) {
    var options = new CompilerOptions();
    options.setCodingConvention(new ClosureCodingConvention());
    options.setCheckTypes(true);
    options.setClosurePass(true); // goog.isObject
    options.setAssumeStaticInheritanceIsNotUsed(!inherits);
    var c = new Quiet();
    c.disableThreads();
    c.init(externs, js, options);
    c.parse();
    return c;
  }

  static TypedScopeCreator create(Compiler c, long[] times) {
    Node externs = c.getRoot().getFirstChild();
    Node js = c.getRoot().getLastChild();
    new GatherModuleMetadata(c, false, c.getOptions().getModuleResolutionMode())
        .process(externs, js);
    new ModuleMapCreator(c, c.getModuleMetadataMap()).process(externs, js);
    long start = System.nanoTime();
    new InferConsts(c).process(externs, js);
    times[0] = System.nanoTime() - start;
    errors = new ArrayList<>();
    start = System.nanoTime();
    var creator = new TypedScopeCreator(c);
    try (var closer = c.getTypeRegistry().getResolver().openForDefinition()) {
      TypedScope top = creator.createScope(c.getRoot(), null);
      NodeTraversal.builder()
          .setCompiler(c)
          .setCallback(
              new NodeTraversal.AbstractScopedCallback() {
                @Override
                public void enterScope(NodeTraversal t) {
                  t.getTypedScope();
                }

                @Override
                public void visit(NodeTraversal t, Node n, Node parent) {}
              })
          .setScopeCreator(creator)
          .traverseWithScope(c.getRoot(), top);
      creator.resolveWeakImportsPreResolution();
    }
    creator.finishAndFreeze();
    times[1] = System.nanoTime() - start;
    return creator;
  }

  static void infer(Compiler c, TypedScopeCreator creator) {
    var reverse = c.getReverseAbstractInterpreter();
    var asserts =
        CodingConvention.AssertionFunctionLookup.of(c.getCodingConvention().getAssertionFunctions());
    NodeTraversal.builder()
        .setCompiler(c)
        .setCallback(
            new NodeTraversal.AbstractScopedCallback() {
              @Override
              public void enterScope(NodeTraversal t) {
                TypedScope s = t.getTypedScope();
                if (s.isCfgRootScope() && !s.isModuleScope()) {
                  ControlFlowGraph<Node> cfg =
                      ControlFlowAnalysis.builder()
                          .setCompiler(c)
                          .setCfgRoot(t.getCurrentNode())
                          .setIncludeEdgeAnnotations(true)
                          .computeCfg();
                  new TypeInference(c, cfg, reverse, s, creator, asserts).analyze();
                }
              }

              @Override
              public void visit(NodeTraversal t, Node n, Node parent) {}
            })
        .setScopeCreator(creator)
        .traverseWithScope(c.getRoot(), creator.createScope(c.getRoot(), null));
    JSType unknown = c.getTypeRegistry().getNativeType(JSTypeNative.UNKNOWN_TYPE);
    for (TypedVar v : creator.getAllSymbols()) {
      if (v.getType() == null) {
        v.setType(unknown);
      }
    }
  }

  static TypeCheck check(Compiler c, TypedScopeCreator creator) {
    var check =
        new TypeCheck(
            c,
            c.getReverseAbstractInterpreter(),
            c.getTypeRegistry(),
            creator.createScope(c.getRoot(), null),
            creator);
    check.process(c.getRoot().getFirstChild(), c.getRoot().getLastChild());
    return check;
  }

  /** The checks after the types; their warnings, in the order of the program, and the time. */
  static List<String> after(Compiler c) throws Exception {
    Node externs = c.getRoot().getFirstChild();
    Node js = c.getRoot().getLastChild();
    var passes = new java.util.LinkedHashMap<String, CompilerPass>();
    passes.put(
        "suspiciousCode",
        new CombinedCompilerPass(
            c,
            List.of(
                new CheckSuspiciousCode(),
                new com.google.javascript.jscomp.lint.CheckDuplicateCase(c),
                new CheckGlobalThis(c))));
    var reachable = new CheckUnreachableCode(c);
    var returns = new CheckMissingReturn(c);
    passes.put("checkControlFlow", new CombinedCompilerPass(c, List.of(reachable, returns)));
    passes.put("checkConsts", new ConstCheck(c));
    passes.put("j2clChecksPass", new J2clChecksPass(c));
    var before = errors;
    var lines = new ArrayList<Object[]>();
    for (var pass : passes.entrySet()) {
      errors = new ArrayList<>();
      long start = System.nanoTime();
      try {
        pass.getValue().process(externs, js);
      } catch (RuntimeException e) {
        if (!e.getMessage().contains("Found unexpected undeclared name")) {
          throw e;
        }
        errors.clear(); // ConstCheck needs VarCheck to declare all names
      }
      System.out.printf("%s %.1f ms, ", pass.getKey(), (System.nanoTime() - start) / 1e6);
      for (JSError e : errors) {
        var w = new java.io.StringWriter();
        b = new BufferedWriter(w);
        b.append(pass.getKey()).append(' ').append(e.getType().key).append(' ');
        b.append(String.valueOf(files.get(e.getSourceName())));
        b.append(':').append(String.valueOf(e.getLineno()));
        b.append(':').append(String.valueOf(e.getCharno())).append(' ');
        text(e.getDescription());
        b.flush();
        long at = ((long) files.get(e.getSourceName()) << 40) + ((long) e.getLineno() << 16) + e.getCharno();
        lines.add(new Object[] {at, w.toString()});
      }
    }
    errors = before;
    lines.sort(
        java.util.Comparator.comparing((Object[] x) -> (Long) x[0]).thenComparing(x -> (String) x[1]));
    var all = new ArrayList<String>();
    lines.forEach(x -> all.add((String) x[1]));
    return all;
  }

  static void rewrite(Compiler c, TypedScopeCreator creator) {
    c.setTypeCheckingHasRun(true);
    new ClosureRewriteModule(c, null, creator.createScope(c.getRoot(), null))
        .process(c.getRoot().getFirstChild(), c.getRoot().getLastChild());
  }

  static boolean local;
  static boolean inherits;
  static List<String> names;

  static String inline(GlobalNamespace.Inlinability i) {
    return switch (i) {
      case INLINE_COMPLETELY -> "Completely";
      case INLINE_BUT_KEEP_DECLARATION -> "ButKeepDeclaration";
      default -> "DoNot";
    };
  }

  /** The names of the global scope with all uses, and what the optimizations may do with them. */
  static void globals(GlobalNamespace g) throws Exception {
    names = new ArrayList<>();
    var bits = GlobalNamespace.Name.class.getDeclaredField("propertyBitSet");
    bits.setAccessible(true);
    var type = GlobalNamespace.Ref.class.getDeclaredField("type");
    type.setAccessible(true);
    for (GlobalNamespace.Name x : g.getAllSymbols()) {
      var w = new java.io.StringWriter();
      b = new BufferedWriter(w);
      b.append("name ");
      text(x.getFullName());
      var doc = x.getJSDocInfo();
      b.append(
          String.format(
              " %x %d %d %d %d %d %d %d %s %s %d %d %d %d %d %d",
              bits.getInt(x),
              x.getGlobalSets(),
              x.getLocalSets(),
              x.getTotalGets(),
              x.getAliasingGets(),
              x.getCallGets(),
              x.getSubclassingGets(),
              x.getDeleteProps(),
              doc == null ? "-" : com.google.javascript.rhino.DumpNodes.bits(doc),
              inline(x.calculateInlinability()),
              x.canCollapse() ? 1 : 0,
              x.canCollapseUnannotatedChildNames() ? 1 : 0,
              x.canEliminate() ? 1 : 0,
              x.needsToBeStubbed() ? 1 : 0,
              x.shouldKeepKeys() ? 1 : 0,
              x.isSimpleStubDeclaration() ? 1 : 0));
      place(x.getDeclaration() == null ? null : x.getDeclaration().getNode());
      place(x.getInitialization() == null ? null : x.getInitialization().getNode());
      for (GlobalNamespace.Ref r : x.getRefs()) {
        b.append(", ");
        for (String part : type.get(r).toString().split("_")) {
          b.append(part.charAt(0)).append(part.substring(1).toLowerCase(java.util.Locale.ROOT));
        }
        b.append(' ').append(r.getNode().getToken().toString());
        place(r.getNode());
      }
      b.flush();
      names.add(w.toString());
    }
  }
  static List<String> exported;

  /** What comes after the checks and before the optimizations. */
  static void export(Compiler c, boolean dumps) throws Exception {
    Node externs = c.getRoot().getFirstChild();
    Node js = c.getRoot().getLastChild();
    long start = System.nanoTime();
    new RewriteCallerCodeLocation(c).process(externs, js);
    long callers = System.nanoTime();
    var namespace = new GlobalNamespace(c, externs, js);
    namespace.getNameForest();
    long global = System.nanoTime();
    if (dumps) {
      globals(namespace);
    }
    long before = System.nanoTime();
    new ProcessDefines.Builder(c)
        .setMode(ProcessDefines.Mode.CHECK)
        .injectNamespace(() -> namespace)
        .build()
        .process(externs, js);
    long defines = System.nanoTime();
    System.out.printf(
        "global names %.1f ms, defines %.1f ms, ", (global - callers) / 1e6, (defines - before) / 1e6);
    var convention = c.getCodingConvention();
    var pass =
        new GenerateExports(
            c,
            local,
            convention.getExportSymbolFunction(),
            convention.getExportPropertyFunction());
    pass.process(externs, js);
    long exports = System.nanoTime();
    new GatherExternProperties(c, GatherExternProperties.Mode.CHECK).process(externs, js);
    System.out.printf(
        "caller locations %.1f ms, exports %.1f ms, extern names %.1f ms%n",
        (callers - start) / 1e6, (exports - defines) / 1e6, (System.nanoTime() - exports) / 1e6);
    exported = new ArrayList<>(new TreeSet<>(pass.getExportedVariableNames()));
  }

  /** The trees after the rewriting, with the types of all nodes. */
  static void rewritten(Compiler c, List<String> last) throws Exception {
    errors.sort(
        java.util.Comparator.comparing((JSError e) -> files.get(e.getSourceName()))
            .thenComparing(e -> e.getLineno())
            .thenComparing(e -> e.getCharno()));
    for (JSError e : errors) {
      b.append("! ").append(e.getType().key).append(' ');
      b.append(String.valueOf(files.get(e.getSourceName())));
      b.append(':').append(String.valueOf(e.getLineno()));
      b.append(':').append(String.valueOf(e.getCharno())).append(' ');
      text(e.getDescription());
      b.append('\n');
    }
    for (Node r = c.getRoot().getFirstChild(); r != null; r = r.getNext()) {
      for (Node s = r.getFirstChild(); s != null; s = s.getNext()) {
        b.append(com.google.javascript.rhino.DumpNodes.text(s));
      }
    }
    nodes(c.getRoot());
    for (String name : new TreeSet<>(c.getDefineNames())) {
      b.append("define ");
      text(name);
      b.append('\n');
    }
    for (String name : exported) {
      b.append("exported ");
      text(name);
      b.append('\n');
    }
    for (String name : new TreeSet<>(c.getExternProperties())) {
      b.append("extern ");
      text(name);
      b.append('\n');
    }
    for (String line : names) {
      b.append(line).append('\n');
    }
    for (String line : last) {
      b.append(line).append('\n');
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
      }
      inherits |= line.equals("--assume_static_inheritance_is_not_used=false");
      local |= line.equals("--export_local_property_definitions");
    }
    int rounds = args[1].matches("\\d+") ? Integer.parseInt(args[1]) : 0;
    boolean infers = args.length > 3;
    boolean checks = infers && (args[3].equals("check") || args[3].equals("rewrite"));
    boolean rewrites = checks && args[3].equals("rewrite");
    long[] times = new long[2];
    do {
      var in = new ArrayList<List<SourceFile>>(List.of(new ArrayList<>(), new ArrayList<>()));
      for (int i = 0; i < names.size(); i++) {
        files.put(names.get(i), i);
        in.get(i < externs ? 0 : 1).add(SourceFile.fromFile(names.get(i)));
      }
      Compiler c = parse(in.get(0), in.get(1));
      TypedScopeCreator s = create(c, times);
      long start = System.nanoTime();
      if (infers) {
        infer(c, s);
      }
      double ms = (System.nanoTime() - start) / 1e6;
      start = System.nanoTime();
      TypeCheck check = checks ? check(c, s) : null;
      double checkMs = (System.nanoTime() - start) / 1e6;
      start = System.nanoTime();
      if (rewrites) {
        errors = new ArrayList<>();
        rewrite(c, s);
        System.out.printf("goog.module %.1f ms, ", (System.nanoTime() - start) / 1e6);
      }
      List<String> last = checks ? after(c) : List.of();
      if (rewrites) {
        files.put(c.SYNTHETIC_EXTERNS_FILE.getName(), names.size());
        export(c, rounds == 0);
      }
      if (rounds > 0) {
        System.out.printf(
            "%.1f ms InferConsts, %.1f ms typed scopes, %.1f ms inference, %.1f ms check%n",
            times[0] / 1e6, times[1] / 1e6, ms, checkMs);
      } else {
        try (var out = Files.newBufferedWriter(Path.of(args[1]))) {
          b = out;
          if (rewrites) {
            rewritten(c, last);
            continue;
          }
          dump(c, s);
          if (check != null) {
            for (TypeMismatch m : c.getTypeValidator().getMismatches()) {
              b.append("mismatch");
              place(m.location());
              type(m.found());
              type(m.required());
              b.append('\n');
            }
            for (String name : List.of("typedCount", "nullCount", "unknownCount")) {
              var f = TypeCheck.class.getDeclaredField(name);
              f.setAccessible(true);
              b.append(String.valueOf(f.get(check))).append('\n');
            }
            for (String line : last) {
              b.append(line).append('\n');
            }
          }
        }
      }
    } while (--rounds > 0);
  }

  static void dump(Compiler c, TypedScopeCreator creator) throws Exception {
    for (JSError e : errors) {
      String code = e.getType().key;
      boolean rhino =
          e.getType() == RhinoErrorReporter.TYPE_PARSE_ERROR
              || e.getType() == RhinoErrorReporter.UNRECOGNIZED_TYPE_ERROR
              || e.getType() == RhinoErrorReporter.CYCLIC_INHERITANCE_ERROR
              || code.startsWith("JSC_BAD_")
              || code.startsWith("JSC_TYPE_");
      rhino &=
          e.getType() != FunctionTypeBuilder.TYPE_REDEFINITION
              && e.getType() != TypeCheck.BIT_OPERATION
              && e.getType() != TypeCheck.UNARY_OPERATION
              && e.getType() != TypeCheck.BINARY_OPERATION
              && !TypeValidator.ALL_DIAGNOSTICS.matches(e);
      b.append("! ").append(rhino ? "" : code);
      b.append(' ').append(String.valueOf(files.get(e.getSourceName())));
      b.append(':').append(String.valueOf(e.getLineno()));
      b.append(':').append(String.valueOf(e.getCharno())).append(' ');
      text(e.getDescription());
      b.append('\n');
    }
    for (TypedScope s : creator.getAllMemoizedScopes()) {
      b.append("scope ").append(s.getRootNode().getToken().toString());
      place(s.getRootNode());
      b.append('\n');
      for (TypedVar v : s.getVarIterable()) {
        text(v.getName());
        place(v.getNode());
        b.append(v.isTypeInferred() ? " ~" : " =").append(v.isMarkedEscaped() ? "e" : "");
        b.append(v.isMarkedAssignedExactlyOnce() ? "1" : "");
        type(v.getType());
        b.append('\n');
        ObjectType o = ObjectType.cast(v.getType());
        FunctionType f = JSType.toMaybeFunctionType(o);
        if (f != null && f.hasInstanceType()) {
          properties("constructor", f);
          properties("prototype", f.getPrototype());
          properties("instance", f.getInstanceType());
          for (ObjectType i : f.getImplementedInterfaces()) {
            b.append("  implements");
            type(i);
            b.append('\n');
          }
          for (ObjectType i : f.getExtendedInterfaces()) {
            b.append("  extends");
            type(i);
            b.append('\n');
          }
        } else if (o != null && f == null && !o.isInstanceType()) {
          properties("object", o);
        }
      }
    }
    nodes(c.getRoot());
  }
}
