//! JSTypeRegistry: the built-in types, the names of types, types from JSDoc, and what types have
//! a property. Also NamedType and JSTypeResolver.
use super::scope::Scope;
use super::*;
use crate::token::Token;
use rustc_hash::FxHashSet;

/// JSTypeNative.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Native {
    Arguments,
    ArgumentsFunction,
    Array,
    ArrayFunction,
    AsyncIterableFunction,
    AsyncIterable,
    AsyncIteratorFunction,
    AsyncIterator,
    AsyncIteratorIterableFunction,
    AsyncIteratorIterable,
    AsyncGeneratorFunction,
    AsyncGenerator,
    BigInt,
    BigIntObject,
    BigIntObjectFunction,
    Boolean,
    BooleanObject,
    BooleanObjectFunction,
    CheckedUnknown,
    Date,
    DateFunction,
    Function,
    FunctionFunction,
    FunctionPrototype,
    FunctionInstancePrototype,
    Gbigint,
    GeneratorFunction,
    Generator,
    IIterableResultFunction,
    IIterableResult,
    IterableFunction,
    Iterable,
    IteratorLikeFunction,
    IteratorLike,
    IteratorFunction,
    Iterator,
    IteratorIterableFunction,
    IteratorIterable,
    IArrayLikeFunction,
    IArrayLike,
    ITemplateArray,
    IObjectFunction,
    IObject,
    IThenableFunction,
    IThenable,
    Null,
    Number,
    NumberObject,
    NumberObjectFunction,
    Promise,
    PromiseFunction,
    Object,
    ObjectFunction,
    ObjectPrototype,
    ReadonlyArray,
    ReadonlyArrayFunction,
    ReadonlyMap,
    ReadonlyMapFunction,
    Map,
    MapFunction,
    RegExp,
    RegExpFunction,
    StringObject,
    StringObjectFunction,
    String,
    SymbolObject,
    SymbolObjectFunction,
    Symbol,
    Thenable,
    Unknown,
    Void,
    All,
    No,
    NoObject,
    GlobalThis,
    LeastFunction,
    GreatestFunction,
    NullVoid,
    NumberStringBoolean,
    ValueTypes,
    NumberSymbol,
    StringSymbol,
    NumberString,
    NumberStringSymbol,
    BigIntNumber,
    BigIntNumberObject,
    BigIntNumberString,
    BigIntNumberStringObject,
    NumberAdditionSupertype,
}

impl Native {
    pub const COUNT: usize = Native::NumberAdditionSupertype as usize + 1;
    pub fn all() -> impl Iterator<Item = Native> {
        // SAFETY: the enum has no fields and its numbers have no gaps.
        (0..Self::COUNT as u8).map(|i| unsafe { std::mem::transmute::<u8, Native>(i) })
    }
}

macro_rules! names {
    ($($field:ident $text:literal)*) => {
        #[derive(Clone, Copy)]
        pub(super) struct Known { $(pub $field: Str,)* }
        impl Known {
            fn new(n: &mut crate::names::Names) -> Known {
                Known { $($field: n.add($text.as_bytes()),)* }
            }
        }
    };
}
names! {
    unknown "?" checked "??" prototype "prototype" call "call" bind "bind" apply "apply"
    value_of "valueOf" to_string "toString" this "this" super_ "super" arguments "arguments"
    object "Object" array "Array" readonly_array "ReadonlyArray" i_array_like "IArrayLike"
    string "String" number "Number" boolean "Boolean" big_int "BigInt" symbol "Symbol" date "Date"
    reg_exp "RegExp" window_object "window.Object" window "Window"
    boolean_value "boolean" number_value "number" bigint_value "bigint" string_value "string"
    undefined "undefined" void "void"
}

/// The template types of the built-in types.
#[derive(Clone, Copy)]
pub struct Keys {
    pub object_index: Type,
    pub object_element: Type,
    pub array: Type,
    pub readonly_array: Type,
    pub readonly_map_key: Type,
    pub readonly_map_value: Type,
    pub map_key: Type,
    pub map_value: Type,
    pub thenable: Type,
    pub promise: Type,
    pub iterable: [Type; 2], // value, return
    pub iterator: [Type; 2],
    pub iterator_like: [Type; 2],
    pub iterator_iterable: [Type; 2],
    pub generator: [Type; 2],
    pub async_iterable: [Type; 2],
    pub async_iterator: [Type; 2],
    pub iterable_result: Type,
}

/// ResolutionKind.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    None,
    Name,
    Typeof,
}

/// The fields of the types that have a name to look up or template types: NamedType,
/// TemplateType, TemplatizedType and NoResolvedType.
#[derive(Clone, Copy)]
pub(super) struct Named {
    pub reference: Str,
    pub templates: List,
    pub scope: Scope,
    /// Of a template type: its transformation.
    pub node: Node,
    pub at: u32,
    pub by: By,
    pub not_null: bool,
    pub only_unknown: bool,
}

impl Default for Named {
    fn default() -> Self {
        Named {
            reference: Str(0),
            templates: List::default(),
            scope: Scope::NULL,
            node: Node::NULL,
            at: crate::node::NOWHERE,
            by: By::None,
            not_null: false,
            only_unknown: false,
        }
    }
}

/// What FunctionTypeBuilder asks of the type of @extends or @implements, once it is known.
#[derive(Clone, Copy)]
pub struct Validator {
    pub implements: bool,
    pub at: Node,
    /// The name of the function.
    pub of: Str,
}

struct Later {
    of: Type,
    key: Key,
    ty: Type,
    inferred: bool,
    node: Node,
}

/// Sets of types by property name. Two equal types are one.
#[derive(Default)]
struct TypeSets {
    sets: FxHashMap<u32, Vec<Type>>,
    known: FxHashSet<(u32, u32)>,
    hashes: FxHashMap<(u32, u64), Vec<Type>>,
}

pub(super) struct Registry {
    pub native: [Type; Native::COUNT],
    pub known: Known,
    pub keys: Keys,
    pub covariant: Vec<(Str, Type)>,
    pub enum_of: FxHashMap<u32, Type>,
    /// The value that an enum was made for.
    pub enum_source: FxHashMap<u32, Node>,
    /// Only of an enum in a goog.module.
    pub enum_module: FxHashMap<u32, Str>,
    /// The comments of the types of enum elements.
    pub enum_docs: FxHashMap<u32, crate::jsdoc::Doc>,
    pub open: bool,
    pub queue: Vec<u32>,
    /// By the root of the scope, 0 for the global one, and the name.
    names: FxHashMap<(u32, u32), Type>,
    non_nullable: FxHashSet<(u32, u32)>,
    namespaces: FxHashMap<u32, Option<(Node, Type)>>, // None: a legacy one
    pub forward_declared: FxHashSet<u32>,
    pub typedefs: FxHashMap<u32, Type>,
    later: Vec<Later>,
    validators: FxHashMap<u32, Validator>,
    plain_with: TypeSets,
    named_with: TypeSets,
    sentinel: Type,
    pub dropped: FxHashSet<u32>,
    pub of_supertypes: FxHashSet<u32>,
}

impl Registry {
    /// getEachReferenceTypeWithProperty.
    pub fn types_with(&self, name: Str) -> &[Type] {
        self.named_with.sets.get(&name.0).map_or(&[], |v| v)
    }
}

/// canPropertyBeDefined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Defined {
    Unknown,
    Known,
    Loose,
    LooseUnion,
}

impl Types {
    pub fn new(mut ast: Ast) -> Types {
        let known = Known::new(&mut ast.names);
        let none = Type::NULL;
        let keys = Keys {
            object_index: none,
            object_element: none,
            array: none,
            readonly_array: none,
            readonly_map_key: none,
            readonly_map_value: none,
            map_key: none,
            map_value: none,
            thenable: none,
            promise: none,
            iterable: [none; 2],
            iterator: [none; 2],
            iterator_like: [none; 2],
            iterator_iterable: [none; 2],
            generator: [none; 2],
            async_iterable: [none; 2],
            async_iterator: [none; 2],
            iterable_result: none,
        };
        let no_prop = Prop {
            owner: none,
            key: Key(0),
            ty: none,
            node: Node::NULL,
            doc: NONE,
            next: 0,
        };
        let null = Rec { link: none, data: 0, resolved: none, map: 0, bits: 0, class: Class::None };
        let empty = List::default();
        let mut t = Types {
            ast,
            warnings: Vec::new(),
            scopes: Default::default(),
            node_types: Vec::new(),
            externs_end: 0,
            recs: vec![null],
            objects: Vec::new(),
            functions: Vec::new(),
            unions: Vec::new(),
            named: vec![Named::default()],
            props: vec![no_prop],
            by_name: HashTable::new(),
            lists: Vec::new(),
            maps: vec![Map { keys: empty, values: empty, resolved: empty }],
            stack: Vec::new(),
            seen: Vec::new(),
            changes: 0,
            version: 1,
            joins: vec![Joined::default(); JOINS],
            all_keys: FxHashMap::default(),
            reg: Registry {
                native: [none; Native::COUNT],
                known,
                keys,
                covariant: Vec::new(),
                enum_of: FxHashMap::default(),
                enum_source: FxHashMap::default(),
                enum_module: FxHashMap::default(),
                enum_docs: FxHashMap::default(),
                open: true,
                queue: Vec::new(),
                names: FxHashMap::default(),
                non_nullable: FxHashSet::default(),
                namespaces: FxHashMap::default(),
                forward_declared: FxHashSet::default(),
                typedefs: FxHashMap::default(),
                later: Vec::new(),
                validators: FxHashMap::default(),
                plain_with: TypeSets::default(),
                named_with: TypeSets::default(),
                sentinel: none,
                dropped: FxHashSet::default(),
                of_supertypes: FxHashSet::default(),
            },
        };
        t.make_natives();
        t.register_natives();
        t.close();
        t
    }

    pub fn native(&self, n: Native) -> Type {
        self.reg.native[n as usize]
    }
    pub fn keys(&self) -> &Keys {
        &self.reg.keys
    }

    // --- JSTypeResolver

    /// openForDefinition: from now on the types are resolved at `close`.
    pub fn open(&mut self) {
        assert!(!self.reg.open);
        self.reg.open = true;
    }
    pub fn close(&mut self) {
        assert!(self.reg.open);
        self.reg.open = false;
        for t in std::mem::take(&mut self.reg.queue) {
            self.resolve(Type(t));
        }
        let this = self.native(Native::GlobalThis);
        if self.is_unknown(this) {
            let w = self.type_by_name(Scope::NULL, self.reg.known.window);
            let w = if w.is_null() { w } else { self.to_object(w) };
            self.set_implicit_prototype(this, if w.is_null() { self.native(Native::Object) } else { w });
        }
    }

    // --- the built-in types

    fn keys_named(&mut self, names: &[&str]) -> Vec<Type> {
        names.iter().map(|n| self.template_named(n)).collect()
    }
    fn template_named(&mut self, name: &str) -> Type {
        let s = self.ast.names.add(name.as_bytes());
        self.new_template(s, Type::NULL, Node::NULL)
    }
    fn set_native(&mut self, n: Native, t: Type) {
        self.reg.native[n as usize] = t;
    }
    fn native_function(&mut self, name: &str, kind: Kind, params: Option<List>, ret: Type, keys: &[Type]) -> Type {
        let mut b = FunctionBuilder::new(self);
        b.name = Some(self.ast.names.add(name.as_bytes()));
        (b.native, b.kind, b.params, b.ret) = (true, kind, params, ret);
        // Of a constructor that gives its instances.
        b.returns_own = ret.is_null() && params.is_some() && matches!(name, "Object" | "Array" | "RegExp");
        if !keys.is_empty() {
            let l = self.list_of(keys);
            b.templates(self, l);
        }
        b.build(self)
    }
    fn native_interface(&mut self, name: &str, keys: &[Type], f: Native, i: Native) -> (Type, Type) {
        let t = self.native_function(name, Kind::Interface, None, Type::NULL, keys);
        let instance = self.instance_type(t);
        self.set_native(f, t);
        self.set_native(i, instance);
        (t, instance)
    }
    fn native_record(&mut self, name: &str, keys: &[Type], f: Native, i: Native) -> (Type, Type) {
        let r = self.native_interface(name, keys, f, i);
        self.set_structural(r.0, true);
        r
    }
    fn native_constructor(
        &mut self,
        name: &str,
        params: List,
        ret: Type,
        keys: &[Type],
        f: Native,
        i: Native,
    ) -> (Type, Type) {
        let t = self.native_function(name, Kind::Constructor, Some(params), ret, keys);
        let instance = self.instance_type(t);
        self.set_native(f, t);
        self.set_native(i, instance);
        (t, instance)
    }
    pub fn templatized_with(&mut self, base: Type, types: &[Type]) -> Type {
        let l = self.list_of(types);
        self.templatize(base, l)
    }
    fn extend_native(&mut self, f: Type, bases: &[Type], types: &[Type]) {
        let l: Vec<Type> = bases.iter().map(|&b| self.templatized_with(b, types)).collect();
        let l = self.list_of(&l);
        self.set_extended(f, l);
    }
    fn implement_native(&mut self, f: Type, base: Type, types: &[Type]) {
        let t = self.templatized_with(base, types);
        let l = self.list_of(&[t]);
        self.set_implemented(f, l);
    }
    pub fn required_params(&mut self, types: &[Type]) -> List {
        let v: Vec<Param> = types.iter().map(|&t| Param::new(t, false, false)).collect();
        self.params_of(&v)
    }
    pub fn varargs(&mut self, t: Type) -> List {
        self.params_of(&[Param::new(t, false, true)])
    }
    pub fn optional_params(&mut self, types: &[Type]) -> List {
        let v: Vec<Param> =
            types.iter().map(|&t| Param::new(self.optional(t), true, false)).collect();
        self.params_of(&v)
    }

    fn make_natives(&mut self) {
        use Native as N;
        let none = Type::NULL;
        for (c, n) in [
            (Class::Boolean, N::Boolean),
            (Class::Null, N::Null),
            (Class::BigInt, N::BigInt),
            (Class::Number, N::Number),
            (Class::String, N::String),
            (Class::Symbol, N::Symbol),
            (Class::Unknown, N::Unknown),
            (Class::Unknown, N::CheckedUnknown),
            (Class::Void, N::Void),
            (Class::All, N::All),
        ] {
            let bits = if n == N::CheckedUnknown { bit::CHECKED } else { 0 };
            let t = self.make(c, none, 0, 0, bits);
            self.done_at_once(t);
            self.set_native(n, t);
        }
        let [boolean, null, bigint, number, string, symbol, unknown, void, all] = [
            N::Boolean, N::Null, N::BigInt, N::Number, N::String, N::Symbol, N::Unknown, N::Void, N::All,
        ]
        .map(|n| self.native(n));

        let mut k = self.reg.keys;
        (k.object_index, k.object_element) =
            (self.template_named("IOBJECT_KEY"), self.template_named("IOBJECT_VALUE"));
        let array_like = self.template_named("VALUE2");
        (k.array, k.readonly_array) = (self.template_named("T"), self.template_named("T"));
        (k.readonly_map_key, k.readonly_map_value) = (self.template_named("K"), self.template_named("V"));
        (k.map_key, k.map_value) = (self.template_named("K"), self.template_named("V"));
        (k.thenable, k.promise) = (self.template_named("TYPE"), self.template_named("TYPE"));
        self.reg.keys = k;

        let function_prototype_name = self.ast.names.add(b"Function.prototype");
        let function_prototype = self.make_object(Some(function_prototype_name), none, true);
        self.set_native(N::FunctionPrototype, function_prototype);
        let name = self.ast.names.add(b"?.prototype");
        let function_instance_prototype = self.make_object(Some(name), none, true);
        self.set_native(N::FunctionInstancePrototype, function_instance_prototype);

        let mut b = FunctionBuilder::new(self);
        b.name = Some(self.ast.names.add(b"Function"));
        (b.kind, b.native, b.this, b.ret) = (Kind::Constructor, true, unknown, unknown);
        b.params = Some(self.varargs(unknown));
        let function = b.build(self);
        self.set_prototype(function, function_instance_prototype, Node::NULL);
        self.set_native(N::Function, function);
        let mut b = FunctionBuilder::new(self);
        b.name = Some(self.ast.names.add(b"Function"));
        (b.kind, b.native, b.this) = (Kind::Constructor, true, function);
        b.params = Some(self.varargs(all));
        let function_function = b.build(self);
        self.set_prototype(function_function, function_prototype, Node::NULL);
        self.set_native(N::FunctionFunction, function_function);

        let name = self.ast.names.add(b"Object.prototype");
        let object_prototype = self.make_object(Some(name), none, true);
        self.set_native(N::ObjectPrototype, object_prototype);
        let p = self.optional_params(&[all]);
        let object_function =
            self.native_function("Object", Kind::Constructor, Some(p), none, &[k.object_index, k.object_element]);
        self.set_prototype(object_function, object_prototype, Node::NULL);
        self.set_native(N::ObjectFunction, object_function);
        let object = self.instance_type(object_function);
        self.set_native(N::Object, object);
        self.reset_implicit_prototype(function_prototype, object);
        self.reset_implicit_prototype(function_instance_prototype, object);

        let (_, i_object) = self.native_interface(
            "IObject",
            &[k.object_index, k.object_element],
            N::IObjectFunction,
            N::IObject,
        );
        for (c, n) in [(Class::No, N::No), (Class::NoObject, N::NoObject)] {
            let mut b = FunctionBuilder::new(self);
            (b.kind, b.returns_own, b.native) = (Kind::None, true, true);
            let t = b.build_as(self, c, bit::NATIVE);
            self.set_native(n, t);
        }
        let no = self.native(N::No);

        const T: [&str; 3] = ["T", "TReturn", "TNext"];
        let v = self.keys_named(&T);
        k.iterable = [v[0], v[1]];
        let (_, iterable) = self.native_interface("Iterable", &v, N::IterableFunction, N::Iterable);
        let v = self.keys_named(&T);
        k.iterator_like = [v[0], v[1]];
        let (_, iterator_like) =
            self.native_interface("IteratorLike", &v, N::IteratorLikeFunction, N::IteratorLike);
        let iterator_keys = self.keys_named(&T);
        k.iterator = [iterator_keys[0], iterator_keys[1]];
        let v = self.keys_named(&T);
        k.iterator_iterable = [v[0], v[1]];
        let (f, iterator_iterable) =
            self.native_interface("IteratorIterable", &v, N::IteratorIterableFunction, N::IteratorIterable);
        self.extend_native(f, &[iterable, iterator_like], &v);
        let nothing = List::default();
        let (f, _) = self.native_constructor(
            "Iterator", nothing, none, &iterator_keys, N::IteratorFunction, N::Iterator,
        );
        self.prototype(f);
        self.implement_native(f, iterator_iterable, &iterator_keys);
        k.iterable_result = self.template_named("TYield");
        self.native_record(
            "IIterableResult", &[k.iterable_result], N::IIterableResultFunction, N::IIterableResult,
        );
        let (f, i_array_like) =
            self.native_record("IArrayLike", &[array_like], N::IArrayLikeFunction, N::IArrayLike);
        self.extend_native(f, &[i_object], &[number, array_like]);
        let (f, readonly_array) = self.native_record(
            "ReadonlyArray", &[k.readonly_array], N::ReadonlyArrayFunction, N::ReadonlyArray,
        );
        self.extend_native(f, &[i_array_like, iterable], &[k.readonly_array]);
        let p = self.varargs(all);
        let (f, array) =
            self.native_constructor("Array", p, none, &[k.array], N::ArrayFunction, N::Array);
        self.prototype(f);
        self.implement_native(f, readonly_array, &[k.array]);

        let strings = self.templatized_with(array, &[string]);
        let f = self.native_function("ITemplateArray", Kind::Constructor, Some(nothing), none, &[]);
        let name = self.ast.names.add(b"ITemplateArray.prototype");
        let p = self.make_object(Some(name), strings, true);
        self.set_prototype(f, p, Node::NULL);
        let i = self.instance_type(f);
        self.merge_supertype_templates(i, strings);
        self.set_native(N::ITemplateArray, i);

        let v = self.keys_named(&T);
        k.generator = [v[0], v[1]];
        let (f, _) = self.native_interface("Generator", &v, N::GeneratorFunction, N::Generator);
        self.extend_native(f, &[iterator_iterable], &v);
        let v = self.keys_named(&T);
        k.async_iterator = [v[0], v[1]];
        let (_, async_iterator) =
            self.native_interface("AsyncIterator", &v, N::AsyncIteratorFunction, N::AsyncIterator);
        let v = self.keys_named(&T);
        k.async_iterable = [v[0], v[1]];
        let (_, async_iterable) =
            self.native_interface("AsyncIterable", &v, N::AsyncIterableFunction, N::AsyncIterable);
        let v = self.keys_named(&T);
        let (f, async_both) = self.native_interface(
            "AsyncIteratorIterable", &v, N::AsyncIteratorIterableFunction, N::AsyncIteratorIterable,
        );
        self.extend_native(f, &[async_iterator, async_iterable], &v);
        let v = self.keys_named(&T);
        let (f, _) =
            self.native_interface("AsyncGenerator", &v, N::AsyncGeneratorFunction, N::AsyncGenerator);
        self.extend_native(f, &[async_both], &v);
        self.reg.keys = k;

        let (f, i_thenable) =
            self.native_interface("IThenable", &[k.thenable], N::IThenableFunction, N::IThenable);
        self.set_struct(f);
        let then = self.ast.names.add(b"then");
        let thenable = self.make_record(vec![(then, unknown, Node::NULL)], true);
        let name = self.ast.names.add(b"Thenable");
        self.set_non_nullable(Scope::NULL, name);
        self.set_native(N::Thenable, thenable);

        let of = self.templatized_with(i_thenable, &[k.promise]);
        let value = self.join_all(&[k.promise, of, thenable, null]);
        let p = self.optional_params(&[value]);
        let resolve = self.make_function(p, unknown);
        let p = self.optional_params(&[all]);
        let reject = self.make_function(p, unknown);
        let p = self.required_params(&[resolve, reject]);
        let executor = self.make_function(p, unknown);
        let p = self.required_params(&[executor]);
        let (f, _) =
            self.native_constructor("Promise", p, none, &[k.promise], N::PromiseFunction, N::Promise);
        self.implement_native(f, i_thenable, &[k.promise]);

        let (f, _) =
            self.native_constructor("Arguments", nothing, none, &[], N::ArgumentsFunction, N::Arguments);
        let l = [i_array_like, iterable].map(|t| self.templatized_with(t, &[unknown]));
        let l = self.list_of(&l);
        self.set_implemented(f, l);

        let any_number_or_string = self.join_all(&[bigint, number, string]);
        self.set_native(N::BigIntNumberString, any_number_or_string);
        let bigint_params = self.required_params(&[any_number_or_string]);
        let one = self.optional_params(&[all]);
        let dates = self.optional_params(&[unknown; 7]);
        let two = self.optional_params(&[all, all]);
        for (name, p, ret, f, i) in [
            ("BigInt", bigint_params, bigint, N::BigIntObjectFunction, N::BigIntObject),
            ("Boolean", one, boolean, N::BooleanObjectFunction, N::BooleanObject),
            ("Date", dates, string, N::DateFunction, N::Date),
            ("Number", one, number, N::NumberObjectFunction, N::NumberObject),
            ("RegExp", two, none, N::RegExpFunction, N::RegExp),
            ("String", one, string, N::StringObjectFunction, N::StringObject),
            ("Symbol", one, symbol, N::SymbolObjectFunction, N::SymbolObject),
        ] {
            let (t, _) = self.native_constructor(name, p, ret, &[], f, i);
            self.prototype(t);
        }
        let f = self.native_function("gbigint", Kind::Interface, None, none, &[]);
        self.prototype(f);
        self.set_native(N::Gbigint, self.instance_type(f));

        let [bigint_object, number_object, string_object, boolean_object] =
            [N::BigIntObject, N::NumberObject, N::StringObject, N::BooleanObject].map(|n| self.native(n));
        let unions: [(Native, &[Type]); 11] = [
            (N::NullVoid, &[null, void]),
            (N::NumberStringBoolean, &[number, string, boolean]),
            (N::ValueTypes, &[number, string, boolean, symbol]),
            (N::NumberSymbol, &[number, symbol]),
            (N::StringSymbol, &[string, symbol]),
            (N::NumberString, &[number, string]),
            (N::BigIntNumber, &[bigint, number]),
            (N::BigIntNumberObject, &[bigint_object, number_object]),
            (N::BigIntNumberStringObject, &[bigint_object, number_object, string_object]),
            (N::NumberStringSymbol, &[number, string, symbol]),
            (N::NumberAdditionSupertype, &[void, null, number, number_object, boolean, boolean_object]),
        ];
        for (n, of) in unions {
            let t = self.join_all(of);
            self.set_native(n, t);
        }
        for (n, ret, param) in [(N::LeastFunction, no, all), (N::GreatestFunction, all, no)] {
            let mut b = FunctionBuilder::new(self);
            (b.native, b.ret, b.params) = (true, ret, Some(self.varargs(param)));
            let t = b.build(self);
            self.set_native(n, t);
        }
        let p = self.required_params(&[all]);
        let f = self.native_function("global this", Kind::Constructor, Some(p), number, &[]);
        self.set_native(N::GlobalThis, self.instance_type(f));
        self.register_property(self.reg.known.prototype, object_function);

        let (f, readonly_map) = self.native_interface(
            "ReadonlyMap",
            &[k.readonly_map_key, k.readonly_map_value],
            N::ReadonlyMapFunction,
            N::ReadonlyMap,
        );
        let either = self.join_all(&[k.readonly_map_key, k.readonly_map_value]);
        let pair = self.templatized_with(array, &[either]);
        self.extend_native(f, &[iterable], &[pair]);
        let mut pairs = [array; 2].map(|_| none);
        for p in &mut pairs {
            let either = self.join_all(&[k.map_key, k.map_value]);
            *p = self.templatized_with(array, &[either]);
        }
        let entries = self.templatized_with(iterable, &[pairs[0]]);
        let list = self.templatized_with(array, &[pairs[1]]);
        let from = self.join_all(&[null, entries, list]);
        let p = self.optional_params(&[from]);
        let (f, _) =
            self.native_constructor("Map", p, none, &[k.map_key, k.map_value], N::MapFunction, N::Map);
        self.prototype(f);
        self.implement_native(f, readonly_map, &[k.map_key, k.map_value]);

        for (name, key) in [
            ("ReadonlyArray", k.readonly_array),
            ("IteratorLike", k.iterator_like[0]),
            ("Iterator", k.iterator[0]),
            ("Generator", k.generator[0]),
            ("AsyncIterator", k.async_iterator[0]),
            ("Iterable", k.iterable[0]),
            ("IteratorIterable", k.iterator_iterable[0]),
            ("IIterableResult", k.iterable_result),
            ("AsyncIterable", k.async_iterable[0]),
        ] {
            let s = self.ast.names.add(name.as_bytes());
            self.reg.covariant.push((s, key));
        }
    }
    fn register_natives(&mut self) {
        use Native as N;
        for n in [
            N::Arguments, N::Array, N::ReadonlyArray, N::Map, N::ReadonlyMap, N::AsyncIterable,
            N::AsyncIterator, N::AsyncIteratorIterable, N::AsyncGenerator, N::BigIntObject, N::BigInt,
            N::Gbigint, N::BooleanObject, N::Boolean, N::IArrayLike, N::Iterable, N::IteratorLike,
            N::Iterator, N::IteratorIterable, N::Generator, N::Date, N::IObject, N::IIterableResult,
            N::ITemplateArray, N::IThenable, N::Null, N::NumberObject, N::Number, N::Object, N::Promise,
            N::RegExp, N::StringObject, N::String, N::SymbolObject, N::Symbol, N::Void,
        ] {
            let name = self.text_bytes(self.native(n));
            self.register_native(n, &name);
        }
        for (n, name) in [
            (N::Null, "Null"),
            (N::Thenable, "Thenable"),
            (N::Void, "Undefined"),
            (N::Void, "void"),
            (N::Function, "Function"),
            (N::GlobalThis, "Global"),
        ] {
            self.register_native(n, name.as_bytes());
        }
    }
    fn register_native(&mut self, n: Native, name: &[u8]) {
        let name = self.ast.names.add(name);
        self.reg.names.insert((0, name.0), self.native(n));
    }
    /// createFunctionTypeList.
    pub fn make_function(&mut self, params: List, ret: Type) -> Type {
        let mut b = FunctionBuilder::new(self);
        (b.params, b.ret) = (Some(params), ret);
        b.build(self)
    }

    // --- names of types

    /// getRootNodeForScope: 0 for the global one.
    fn table_of(&self, s: Scope) -> u32 {
        if s.is_null() {
            return 0;
        }
        let root = self.scope_root(s);
        if root.is_null() || matches!(self.ast.token(root), Token::ROOT | Token::SCRIPT) { 0 } else { root.0 }
    }
    fn first_part(&mut self, name: Str) -> Str {
        self.ast.names.parts(name).map_or(name, |p| p.root)
    }
    fn lookup_scope(&mut self, s: Scope, name: Str) -> Scope {
        if s.is_null() || self.scope_parent(s).is_null() {
            return s;
        }
        let root = self.first_part(name);
        self.scope_that_declares(s, root)
    }
    fn in_table(&self, s: Scope, name: Str) -> Type {
        self.reg.names.get(&(self.table_of(s), name.0)).copied().unwrap_or(Type::NULL)
    }
    /// getType(scope, name): null if there is none.
    pub fn type_by_name(&mut self, s: Scope, name: Str) -> Type {
        let t = self.template_in_scope(s, name);
        if !t.is_null() {
            return t;
        }
        let from = self.lookup_scope(s, name);
        let t = self.in_table(from, name);
        if !t.is_null() {
            return t;
        }
        self.by_parts(if from.is_null() { s } else { from }, name)
    }
    /// resolveViaComponents.
    fn by_parts(&mut self, s: Scope, name: Str) -> Type {
        if name == Str(0) || s.is_null() {
            return Type::NULL;
        }
        let root = self.first_part(name);
        let v = self.find(s, root);
        let local = v != 0 && !self.scope_parent(self.var(v).scope).is_null();
        if !local {
            let t = self.by_namespace(name);
            if !t.is_null() {
                return t;
            }
        }
        let v = self.own_var(s, root);
        if v == 0 {
            return Type::NULL;
        }
        let from = self.ast.names.get(root).len();
        self.by_properties(self.var(v).ty, Node::NULL, name, from)
    }
    /// resolveViaClosureNamespace.
    pub fn by_namespace(&mut self, name: Str) -> Type {
        if self.reg.namespaces.is_empty() {
            return Type::NULL;
        }
        let mut prefix = name;
        loop {
            match self.reg.namespaces.get(&prefix.0) {
                Some(None) => return Type::NULL,
                Some(&Some((node, ty))) => {
                    let end = self.ast.names.get(prefix).len();
                    return self.by_properties(ty, node, name, end);
                }
                None => {}
            }
            let Some(p) = self.ast.names.parts(prefix) else { return Type::NULL };
            prefix = p.owner;
        }
    }
    /// resolveViaPropertyGivenSlot, for the parts of the name after `from`.
    fn by_properties(&mut self, mut ty: Type, node: Node, name: Str, from: usize) -> Type {
        let rest = self.ast.names.get(name)[from..].to_vec();
        if rest.is_empty() {
            let t = self.typedef_of(node);
            if !t.is_null() {
                return t;
            }
        }
        if ty.is_null() || self.is_all(ty) || self.is_no_type(ty) {
            return Type::NULL;
        }
        // The text before the first dot is empty.
        let mut parts = rest.split(|&c| c == b'.').skip(1).peekable();
        while let Some(part) = parts.next() {
            let o = if ty.is_null() { ty } else { self.to_object(ty) };
            if o.is_null() || part.is_empty() {
                return Type::NULL;
            }
            let k = Key::from(self.ast.names.add(part));
            let p = self.own_slot(o, k);
            if p == 0 && !(k == Key::from(self.reg.known.prototype) && self.has_own_prototype(o)) {
                return Type::NULL;
            }
            if parts.peek().is_none() {
                let node = self.property_node(o, k);
                let t = self.typedef_of(node);
                if !t.is_null() {
                    return t;
                }
            }
            ty = self.property_type(o, k);
        }
        let f = self.function(ty);
        if !f.is_null() && self.has_instance_type(f) {
            return self.instance_type(f);
        }
        if self.is_no_object(ty) {
            return self.native(Native::NoObject);
        }
        if self.class(ty) == Class::Enum { self.link(ty) } else { Type::NULL }
    }
    fn has_own_prototype(&self, t: Type) -> bool {
        let t = self.strip(t);
        self.is_function_class(t) && self.fun(t).prototype != 0
    }
    pub fn typedef_of(&self, n: Node) -> Type {
        if n.is_null() { Type::NULL } else { self.reg.typedefs.get(&n.0).copied().unwrap_or(Type::NULL) }
    }
    pub fn set_typedef(&mut self, n: Node, t: Type) {
        self.reg.typedefs.insert(n.0, t);
    }
    pub fn declare_type(&mut self, s: Scope, name: Str, t: Type) -> bool {
        let s = self.lookup_scope(s, name);
        self.declare_type_here(s, name, t)
    }
    /// declareTypeForExactScope.
    pub fn declare_type_here(&mut self, s: Scope, name: Str, t: Type) -> bool {
        if !self.in_table(s, name).is_null() {
            return false;
        }
        self.reg.names.insert((self.table_of(s), name.0), t);
        true
    }
    pub fn overwrite_type(&mut self, s: Scope, name: Str, t: Type) {
        let s = self.lookup_scope(s, name);
        self.reg.names.insert((self.table_of(s), name.0), t);
    }
    /// registerTemplateTypeNamesInScope.
    pub fn name_templates(&mut self, keys: &[Type], root: Node) {
        for &k in keys {
            let name = self.named[self.rec(k).data as usize].reference;
            self.reg.names.insert((root.0, name.0), k);
        }
    }
    /// identifyNonNullableName.
    pub fn set_non_nullable(&mut self, s: Scope, name: Str) {
        let s = self.lookup_scope(s, name);
        self.reg.non_nullable.insert((self.table_of(s), name.0));
    }
    pub fn is_non_nullable(&mut self, s: Scope, name: Str) -> bool {
        let s = self.lookup_scope(s, name);
        self.reg.non_nullable.contains(&(self.table_of(s), name.0))
    }
    /// The same two before there are typed scopes: by the root of the scope that has the name.
    pub fn set_non_nullable_in(&mut self, table: u32, name: Str) {
        self.reg.non_nullable.insert((table, name.0));
    }
    pub fn is_non_nullable_in(&self, table: u32, name: Str) -> bool {
        self.reg.non_nullable.contains(&(table, name.0))
    }
    pub fn declare_forward(&mut self, name: Str) {
        self.reg.forward_declared.insert(name.0);
    }
    pub fn set_namespace(&mut self, name: Str, of: Option<(Node, Type)>) {
        self.reg.namespaces.insert(name.0, of);
    }

    /// getType with a place: a name that has no type yet gets a NamedType.
    pub fn type_or_name(&mut self, s: Scope, name: Str, at: u32) -> Type {
        let k = &self.reg.known;
        for (n, t) in [
            (k.boolean_value, Native::Boolean),
            (k.number_value, Native::Number),
            (k.bigint_value, Native::BigInt),
            (k.string_value, Native::String),
            (k.undefined, Native::Void),
            (k.void, Native::Void),
        ] {
            if n == name {
                return self.native(t);
            }
        }
        if !s.is_null() {
            let this = self.scope_this(s);
            if !this.is_null() && self.is_object_class(this) {
                let t = self.last_key_by_name(this, name);
                if !t.is_null() {
                    return t;
                }
            }
        }
        let t = self.type_by_name(s, name);
        if !t.is_null() {
            return t;
        }
        let named = Named { reference: name, scope: s, at, by: By::Name, ..Named::default() };
        self.make_named(named, self.native(Native::Unknown))
    }
    pub(super) fn make_named(&mut self, n: Named, to: Type) -> Type {
        let row = self.named.len() as u32;
        self.named.push(n);
        let t = self.make(Class::Named, to, row, 0, 0);
        self.done(t);
        t
    }
    fn bang(&mut self, t: Type) -> Type {
        let n = self.named[self.rec(t).data as usize];
        if n.not_null {
            return t;
        }
        if self.is_resolved(t) {
            if self.is_no_resolved(t) || self.is_unknown(t) {
                return t;
            }
            return self.restrict_not_null_or_undefined(self.link(t));
        }
        self.make_named(Named { not_null: true, ..n }, self.link(t))
    }

    // --- NamedType.resolveInternal

    pub(super) fn resolve_named(&mut self, t: Type) -> Type {
        let row = self.rec(t).data as usize;
        let n = self.named[row];
        let base = self.stack.len();
        for i in 0..n.templates.len() {
            let r = self.resolve(self.at(n.templates, i));
            self.stack.push(r.0);
        }
        let mut args = self.pop_list(base);
        if n.by == By::None {
            let r = self.resolve(self.link(t));
            self.rec_mut(t).link = r;
            return t;
        }
        if n.scope.is_null() {
            return t;
        }
        if n.by == By::Typeof { self.resolve_typeof(t, n) } else { self.resolve_by_name(t, n) }
        let r = self.resolve(self.link(t));
        self.rec_mut(t).link = r;
        if self.is_inheritance_cyclic(t) {
            self.name_is_cyclic(t);
        }
        self.finish_later(t);
        let mut to = self.link(t);
        if self.is_no_resolved(t) {
            return to;
        }
        self.named[row].scope = Scope::NULL;
        if !self.is_object_class(to) || args.is_empty() || !self.is_raw_templatized(to) {
            return to;
        }
        let keys = self.template_param_count(to);
        if keys < args.len() {
            args = args.part(0, keys);
        }
        to = self.templatize(to, args);
        let r = self.resolve(to);
        self.rec_mut(t).link = r;
        to
    }
    fn resolve_typeof(&mut self, t: Type, n: Named) {
        let text = self.ast.names.get(n.reference)[b"typeof ".len()..].to_vec();
        let name = self.ast.names.add(&text);
        let mut to = self.look_up(n.scope, name);
        if to.is_null() || self.is_unknown(to) {
            if self.reg.forward_declared.contains(&name.0) {
                return self.name_is_missing(t, n);
            }
            let text = "Missing type for `typeof` value. The value must be declared and const.";
            self.warnings.push(Warning { at: n.at, code: "", text: text.into() });
            to = self.native(Native::Unknown);
        } else if self.is_literal_object(to) {
            to = self.make_named(Named { reference: n.reference, ..Named::default() }, to);
        }
        self.name_is(t, n, to);
    }
    fn resolve_by_name(&mut self, t: Type, n: Named) {
        let to = self.type_by_name(n.scope, n.reference);
        if !to.is_null() {
            return self.name_is(t, n, to);
        }
        if self.reg.forward_declared.contains(&n.reference.0) {
            return self.name_is_missing(t, n);
        }
        let name = String::from_utf8_lossy(self.ast.names.get(n.reference)).into_owned();
        let mut text = format!("Bad type annotation. Unknown type {name}");
        let root = self.first_part(n.reference);
        let v = self.find(n.scope, root);
        if v != 0 {
            let above = self.scope_parent(self.var(v).scope);
            if !above.is_null() && self.find(above, root) != 0 {
                let root = String::from_utf8_lossy(self.ast.names.get(root));
                text += &format!(
                    "\nIt's possible that a local variable called '{root}' is shadowing the \
                     intended global namespace."
                );
            } else {
                text += &format!("\nIt's possible that '{name}' refers to a value, not a type.");
            }
        }
        self.warnings.push(Warning { at: n.at, code: "", text });
    }
    /// setReferencedAndResolvedType.
    fn name_is(&mut self, t: Type, n: Named, mut to: Type) {
        if n.not_null {
            to = self.restrict_not_null_or_undefined(to);
        }
        self.validate_name(t, to);
        self.rec_mut(t).link = to;
        if (self.class(to) == Class::EnumElement && self.link(to) == t) || to == t {
            self.name_is_cyclic(t);
        }
    }
    fn name_is_cyclic(&mut self, t: Type) {
        self.rec_mut(t).link = self.native(Native::Unknown);
        let n = self.named[self.rec(t).data as usize];
        let name = String::from_utf8_lossy(self.ast.names.get(n.reference));
        let text = format!("Cycle detected in inheritance chain of type {name}");
        self.warnings.push(Warning { at: n.at, code: "", text });
    }
    fn name_is_missing(&mut self, t: Type, n: Named) {
        let row = self.named.len() as u32;
        self.named.push(Named { reference: n.reference, templates: n.templates, ..Named::default() });
        let to = self.make(Class::NoResolved, Type::NULL, row, 0, 0);
        self.done_at_once(to);
        self.rec_mut(t).link = to;
        self.validate_name(t, to);
    }
    fn validate_name(&mut self, t: Type, to: Type) {
        if let Some(&v) = self.reg.validators.get(&t.0) {
            self.validate(v, to);
        }
    }
    /// setValidator: false if the type is not what the tag needs.
    pub fn set_validator(&mut self, t: Type, v: Validator) -> bool {
        match self.class(t) {
            Class::Named if !self.is_resolved(t) => {
                self.reg.validators.insert(t.0, v);
                true
            }
            Class::Named | Class::Templatized => self.set_validator(self.link(t), v),
            _ => self.validate(v, t),
        }
    }
    fn validate(&mut self, v: Validator, t: Type) -> bool {
        let of = if v.of == Str(0) { "<anonymous>".into() } else { self.ast.names.text(v.of) };
        let empty = |x: &mut Types| {
            let tag = if v.implements { "@implements" } else { "@extends" };
            x.warn("JSC_RESOLVED_TAG_EMPTY", v.at, format!("Could not resolve type in {tag} tag of {of}"));
            false
        };
        if !self.is_object_class(t) {
            if v.implements {
                self.warn("JSC_IMPLEMENTS_NON_INTERFACE", v.at, "can only implement interfaces".into());
            } else {
                let text = format!("{of} @extends non-object type {}", self.text(t));
                self.warn("JSC_EXTENDS_NON_OBJECT", v.at, text);
            }
            return false;
        }
        if self.is_empty_type(t) {
            return empty(self);
        }
        if self.is_unknown(t) && !self.has_more_to_resolve(t) && (v.implements || !self.is_template(t)) {
            return empty(self);
        }
        true
    }
    /// FunctionTypeBuilder.hasMoreTagsToResolve.
    fn has_more_to_resolve(&mut self, t: Type) -> bool {
        let c = self.constructor(t);
        if !c.is_null() {
            let l = self.fun(c).extended;
            if (0..l.len()).any(|i| !self.is_resolved(self.at(l, i))) {
                return true;
            }
        }
        let p = self.implicit_prototype(t);
        !p.is_null() && !self.is_resolved(p)
    }
    pub(super) fn define_later(&mut self, t: Type, key: Key, ty: Type, inferred: bool, node: Node) {
        self.reg.later.push(Later { of: t, key, ty, inferred, node });
    }
    /// finishPropertyContinuations.
    fn finish_later(&mut self, t: Type) {
        if !self.reg.later.iter().any(|l| l.of == t) {
            return;
        }
        let (mine, rest) = std::mem::take(&mut self.reg.later).into_iter().partition(|l| l.of == t);
        self.reg.later = rest;
        let mine: Vec<Later> = mine;
        let to = self.link(t);
        if self.is_object_class(to) && !self.is_unknown(to) {
            for l in mine {
                self.define(t, l.key, l.ty, l.inferred, l.node);
            }
        }
    }

    // --- types by property

    pub fn register_property(&mut self, name: Str, mut t: Type) {
        let u = self.union(t);
        if !u.is_null() {
            let l = self.alternates(u);
            for i in 0..l.len() {
                self.register_property(name, self.at(l, i));
            }
            return;
        }
        let r = self.restrict_not_null_or_undefined(t);
        if self.is_record(r) || self.is_literal_object(r) {
            if self.reg.sentinel.is_null() {
                self.reg.sentinel = self.make_anonymous(None);
            }
            t = self.reg.sentinel;
        }
        let named = self.is_object_class(t) && self.has_reference_name(t);
        // Taken out: `hash` and `equal` need all of `self`, and do not use the sets.
        let r = &mut self.reg;
        let mut s = std::mem::take(if named { &mut r.named_with } else { &mut r.plain_with });
        if s.known.insert((name.0, t.0)) {
            let h = self.hash(t);
            let same = s.hashes.entry((name.0, h)).or_default();
            if !same.iter().any(|&x| self.equal(x, t)) {
                same.push(t);
                s.sets.entry(name.0).or_default().push(t);
            }
        }
        let r = &mut self.reg;
        *(if named { &mut r.named_with } else { &mut r.plain_with }) = s;
    }
    pub fn can_property_be_defined(&mut self, t: Type, name: Str) -> Defined {
        let k = Key::from(name);
        let is_struct = self.is_struct(t);
        if is_struct || (!self.is_empty_type(t) && !self.is_unknown(t)) {
            match self.property_kind(t, k, true) {
                Has::Present => return Defined::Known,
                Has::Maybe => return Defined::LooseUnion,
                Has::Absent if is_struct => return Defined::Unknown,
                Has::Absent => {}
            }
        }
        let count = |s: &TypeSets| s.sets.get(&name.0).map_or(0, |v| v.len());
        let (n, m) = (count(&self.reg.plain_with), count(&self.reg.named_with));
        for i in 0..n + m {
            let s = if i < n { &self.reg.plain_with } else { &self.reg.named_with };
            let x = s.sets[&name.0][if i < n { i } else { i - n }];
            let g = self.meet(x, t);
            if !self.is_empty_type(g) {
                let r = self.record(g);
                if !r.is_null() && !self.has(r, bit::DECLARED) {
                    continue;
                }
                return Defined::Loose;
            }
        }
        let r = self.record(t);
        if !r.is_null() && self.reg.dropped.contains(&name.0) {
            for k in self.own_keys(r) {
                if k.as_str().is_some_and(|s| self.reg.of_supertypes.contains(&s.0)) {
                    return Defined::Loose;
                }
            }
        }
        Defined::Unknown
    }

    // --- types from JSDoc

    /// JSTypeExpression.evaluate: keeps the type at the node.
    pub fn evaluate(&mut self, n: Node, s: Scope) -> Type {
        let t = self.from_doc(n, s);
        self.set_node_type(n, t);
        t
    }
    /// createTypeFromCommentNode.
    pub fn from_doc(&mut self, n: Node, s: Scope) -> Type {
        let first = self.ast.first(n);
        match self.ast.token(n) {
            Token::LC => self.record_from_doc(first, s),
            Token::BANG => {
                let t = self.from_doc(first, s);
                if self.is_named(t) { self.bang(t) } else { self.restrict_not_null_or_undefined(t) }
            }
            Token::QMARK if first.is_null() => self.native(Native::Unknown),
            Token::QMARK => {
                let t = self.from_doc(first, s);
                self.nullable(t)
            }
            Token::EQUALS => {
                let t = self.from_doc(first, s);
                self.optional(t)
            }
            Token::ITER_REST => self.from_doc(first, s),
            Token::STAR => self.native(Native::All),
            Token::PIPE => {
                let base = self.stack.len();
                let mut c = first;
                while !c.is_null() {
                    let t = self.from_doc(c, s);
                    self.stack.push(t.0);
                    c = self.ast.next(c);
                }
                let t = self.join_stack(base);
                self.stack.truncate(base);
                t
            }
            Token::EMPTY => self.native(Native::Unknown),
            Token::VOID => self.native(Native::Void),
            Token::TYPEOF => self.typeof_from_doc(n, s),
            Token::STRINGLIT => self.name_from_doc(n, s),
            Token::FUNCTION => self.function_from_doc(first, s),
            t => panic!("a {} in a type", t.name()),
        }
    }
    fn typeof_from_doc(&mut self, n: Node, s: Scope) -> Type {
        let name = self.ast.string(self.ast.first(n));
        let mut full = b"typeof ".to_vec();
        full.extend_from_slice(self.ast.names.get(name));
        let full = self.ast.names.add(&full);
        let root = self.first_part(name);
        let declares = self.scope_that_declares(s, root);
        let v = self.find(s, root);
        let t = self.look_up(s, name);
        if t.is_null() || self.is_unknown(t) || self.var(v).scope != declares {
            let at = self.ast.place(n)[0];
            let named = Named { reference: full, scope: s, at, by: By::Typeof, ..Named::default() };
            return self.make_named(named, self.native(Native::Unknown));
        }
        if self.is_literal_object(t) {
            return self.make_named(Named { reference: full, ..Named::default() }, t);
        }
        t
    }
    fn name_from_doc(&mut self, n: Node, s: Scope) -> Type {
        let name = self.ast.string(n);
        let t = self.type_or_name(s, name, self.ast.place(n)[0]);
        let args = self.args_from_doc(t, n, s);
        if self.is_named(t) && !self.is_resolved(t) {
            let Some(templates) = args else { return self.nullable_from_doc(n, t, s) };
            let named = self.named[self.rec(t).data as usize];
            let t = self.make_named(Named { templates, ..named }, self.link(t));
            return self.nullable_from_doc(n, t, s);
        }
        if !self.is_object_class(t) {
            return t;
        }
        match args {
            Some(l) if self.is_raw_templatized(t) => {
                let t = self.templatize(t, l);
                self.nullable_from_doc(n, t, s)
            }
            _ => self.nullable_from_doc(n, t, s),
        }
    }
    /// addNullabilityBasedOnParseContext.
    fn nullable_from_doc(&mut self, n: Node, t: Type, s: Scope) -> Type {
        let parent = self.ast.parent(n);
        if self.is_non_nullable(s, self.ast.string(n))
            || self.is_template(t)
            || (!parent.is_null() && self.ast.token(parent) == Token::BANG)
        {
            return t;
        }
        self.nullable(t)
    }
    /// parseTemplateArgs.
    fn args_from_doc(&mut self, of: Type, n: Node, s: Scope) -> Option<List> {
        let list = self.ast.first(n);
        if list.is_null() {
            return None;
        }
        let name = self.ast.string(n);
        let base = self.stack.len();
        let k = &self.reg.known;
        let first = self.ast.first(list);
        if (name == k.object || name == k.window_object)
            && !first.is_null()
            && self.ast.next(first).is_null()
        {
            self.stack.push(self.native(Native::Unknown).0);
        }
        let mut c = first;
        while !c.is_null() {
            let t = self.from_doc(c, s);
            self.stack.push(t.0);
            c = self.ast.next(c);
        }
        let l = self.pop_list(base);
        if self.is_named(of) && !self.is_resolved(of) {
            return Some(l);
        }
        let most = self.template_param_count(of);
        if l.len() <= most {
            return Some(l);
        }
        if !self.is_unknown(of) && !self.is_non_nullable(s, name) {
            let mut extra = first;
            for _ in 0..most {
                extra = self.ast.next(extra);
            }
            let found = l.len();
            self.warn_at_node(
                extra,
                format!("Too many template parameters\nFound {found}, required at most {most}"),
            );
        }
        Some(l.part(0, most))
    }
    fn function_from_doc(&mut self, mut n: Node, s: Scope) -> Type {
        let mut b = FunctionBuilder::new(self);
        let token = self.ast.token(n);
        if matches!(token, Token::THIS | Token::NEW) {
            let c = self.ast.first(n);
            let t = self.from_doc(c, s);
            b.this = if self.is_null_or_void(t) { t } else { self.restrict_not_null_or_undefined(t) };
            if token == Token::NEW {
                b.kind = Kind::Constructor;
                if !self.is_null_or_void(t) && !self.is_object_class(b.this) {
                    b.this = Type::NULL;
                    self.warn_at_node(c, "constructed type must be an object type".into());
                }
            }
            n = self.ast.next(n);
        }
        let base = self.stack.len();
        if self.ast.token(n) == Token::PARAM_LIST {
            let (mut optional, mut variadic) = (false, false);
            let mut c = self.ast.first(n);
            while !c.is_null() {
                let first = self.ast.first(c);
                let p = match self.ast.token(c) {
                    Token::ITER_REST => {
                        let t = if first.is_null() { self.native(Native::Unknown) } else { self.from_doc(first, s) };
                        (!variadic).then_some(Param::new(t, false, true))
                    }
                    Token::EQUALS => {
                        let t = self.from_doc(c, s);
                        if variadic {
                            self.warn_at_node(c, "variable length argument must be last.".into());
                            None
                        } else {
                            Some(Param::new(self.optional(t), true, false))
                        }
                    }
                    _ => {
                        let t = self.from_doc(c, s);
                        (!optional && !variadic).then_some(Param::new(t, false, false))
                    }
                };
                if let Some(p) = p {
                    (optional, variadic) = (p.optional, p.variadic);
                    self.stack.push(p.pack());
                }
                c = self.ast.next(c);
            }
            n = self.ast.next(n);
        }
        b.params = Some(self.pop_list(base));
        b.ret = self.from_doc(n, s);
        b.build(self)
    }
    fn record_from_doc(&mut self, list: Node, s: Scope) -> Type {
        let mut fields = Vec::new();
        let mut c = self.ast.first(list);
        while !c.is_null() {
            let (name, ty) = if self.ast.token(c) == Token::COLON {
                let ty = self.from_doc(self.ast.last(c), s);
                (self.ast.first(c), ty)
            } else {
                (c, self.native(Native::Unknown))
            };
            let mut key = self.ast.string(name);
            let text = self.ast.names.get(key);
            if text.starts_with(b"'") || text.starts_with(b"\"") {
                let text = text[1..text.len() - 1].to_vec();
                key = self.ast.names.add(&text);
            }
            fields.push((key, ty, name));
            c = self.ast.next(c);
        }
        self.make_record(fields, true)
    }
}
