//! Проверяем реальные export-атрибуты, а не вручную отмеченный список готовности.
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::path::Path;

use syn::{Attribute, FnArg, ImplItem, Item, Signature, Type, Visibility};

type Surface = BTreeMap<String, usize>;

fn attribute(attributes: &[Attribute], name: &str) -> bool {
    attributes.iter().any(|attribute| {
        attribute
            .path()
            .segments
            .last()
            .is_some_and(|part| part.ident == name)
    })
}

fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && matches!(attribute.parse_args::<syn::Meta>(), Ok(syn::Meta::Path(path)) if path.is_ident("test"))
    })
}

fn insert(output: &mut Surface, owner: &str, name: &str, arity: usize) {
    let key = format!("{owner}::{name}");
    assert!(
        output.insert(key.clone(), arity).is_none(),
        "ambiguous exported operation: {key}"
    );
}

fn optional_name(argument: &FnArg) -> Option<&syn::Ident> {
    let FnArg::Typed(argument) = argument else {
        return None;
    };
    let syn::Pat::Ident(name) = argument.pat.as_ref() else {
        return None;
    };
    let Type::Path(ty) = argument.ty.as_ref() else {
        return None;
    };
    if !ty
        .path
        .segments
        .last()
        .is_some_and(|part| part.ident == "Option")
    {
        return None;
    }
    Some(&name.ident)
}

// A legacy JS call can still supply a removed optional argument. An unconditional
// typed refusal at function entry gives this argument no supported native operation.
fn refused_on_presence(name: &syn::Ident, body: &syn::Block) -> bool {
    use quote::{ToTokens, quote};
    let Some(syn::Stmt::Expr(syn::Expr::If(guard), _)) = body.stmts.first() else {
        return false;
    };
    if guard.cond.to_token_stream().to_string() != quote!(#name.is_some()).to_string() {
        return false;
    }
    let [syn::Stmt::Expr(syn::Expr::Return(exit), _)] = guard.then_branch.stmts.as_slice() else {
        return false;
    };
    matches!(exit.expr.as_deref(), Some(syn::Expr::Call(call)) if
        matches!(call.func.as_ref(), syn::Expr::Path(path) if path.path.is_ident("Err")))
}

fn native_option(name: &syn::Ident) -> Option<&'static str> {
    if name == "opacities" {
        Some("opacities")
    } else if name == "priority" {
        Some("priority")
    } else {
        None
    }
}

fn operation(
    output: &mut Surface,
    binding: &str,
    owner: &str,
    signature: &Signature,
    body: &syn::Block,
    primary_constructor: bool,
) {
    let name = if primary_constructor {
        "init".to_string()
    } else {
        signature.ident.to_string()
    };
    let mut arity = signature
        .inputs
        .iter()
        .filter(|arg| matches!(arg, FnArg::Typed(_)))
        .count();
    // Each optional JS suffix adds an operation while UniFFI retains the
    // original non-optional signatures for already compiled clients.
    if binding == "wasm_bindgen" {
        for argument in signature.inputs.iter().rev() {
            let Some(parameter) = optional_name(argument) else {
                break;
            };
            if refused_on_presence(parameter, body) {
                arity -= 1;
                continue;
            }
            let Some(option) = native_option(parameter) else {
                break;
            };
            let extended = match name.strip_suffix("_with") {
                Some(base) => format!("{base}_with_{option}_and_host"),
                None => format!("{name}_with_{option}"),
            };
            insert(output, owner, &extended, arity);
            arity -= 1;
        }
    }
    insert(output, owner, &name, arity);
}

fn exported_items(items: &[Item], binding: &str, output: &mut Surface) {
    for item in items {
        match item {
            Item::Fn(function)
                if attribute(&function.attrs, binding)
                    && !test_only(&function.attrs)
                    && matches!(function.vis, Visibility::Public(_)) =>
            {
                operation(output, binding, "fn", &function.sig, &function.block, false);
            }
            Item::Impl(implementation)
                if attribute(&implementation.attrs, binding)
                    && !test_only(&implementation.attrs) =>
            {
                let Type::Path(path) = implementation.self_ty.as_ref() else {
                    panic!("exported receiver must have a named type");
                };
                let owner = path
                    .path
                    .segments
                    .last()
                    .expect("receiver name")
                    .ident
                    .to_string();
                for item in &implementation.items {
                    if let ImplItem::Fn(method) = item {
                        if matches!(method.vis, Visibility::Public(_)) && !test_only(&method.attrs)
                        {
                            // Both bindings expose a primary constructor in the target language.
                            let primary = method.sig.ident == "new"
                                && method.attrs.iter().any(|attr| {
                                    attr.path()
                                        .segments
                                        .last()
                                        .is_some_and(|part| part.ident == "constructor")
                                        || (attr.path().is_ident("wasm_bindgen")
                                            && attr
                                                .parse_args::<syn::Ident>()
                                                .is_ok_and(|name| name == "constructor"))
                                });
                            operation(output, binding, &owner, &method.sig, &method.block, primary);
                        }
                    }
                }
            }
            Item::Mod(module) if !test_only(&module.attrs) => {
                if let Some((_, items)) = &module.content {
                    exported_items(items, binding, output);
                }
            }
            _ => {}
        }
    }
}

fn module_surface(path: &Path, binding: &str, output: &mut Surface) {
    let source = std::fs::read_to_string(path).expect("binding module must be readable");
    let module = syn::parse_file(&source).expect("binding must parse as Rust");
    exported_items(&module.items, binding, output);
    let parent = path.parent().expect("module parent");
    let directory = match path.file_stem().and_then(|name| name.to_str()) {
        Some("lib" | "main" | "mod") => parent.to_path_buf(),
        Some(name) => parent.join(name),
        None => panic!("module name"),
    };
    for item in module.items {
        if let Item::Mod(module) = item {
            if module.content.is_none() && !test_only(&module.attrs) {
                assert!(
                    !attribute(&module.attrs, "path"),
                    "custom binding module paths need explicit resolution"
                );
                let file = directory.join(format!("{}.rs", module.ident));
                let file = if file.is_file() {
                    file
                } else {
                    directory.join(module.ident.to_string()).join("mod.rs")
                };
                module_surface(&file, binding, output);
            }
        }
    }
}

fn missing_operations<'a>(portable: &'a Surface, native: &Surface) -> Vec<&'a str> {
    portable
        .iter()
        .filter_map(|(key, arity)| (native.get(key) != Some(arity)).then_some(key.as_str()))
        .collect()
}

#[test]
fn native_surface_covers_every_exported_wasm_operation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("audit crate must have a workspace directory");
    let mut portable = Surface::new();
    let mut native = Surface::new();
    module_surface(
        &root.join("labcolors-wasm/src/lib.rs"),
        "wasm_bindgen",
        &mut portable,
    );
    module_surface(
        &root.join("labcolors-ffi/src/lib.rs"),
        "export",
        &mut native,
    );
    assert_eq!(
        portable.get("fn::compile_program_wire"),
        Some(&2),
        "canonical product root is missing"
    );
    assert_eq!(portable.get("ProgramRuntime::update_observed"), Some(&4));
    // Sharing compiled browser code between Workers is host initialization.
    // Swift and Kotlin already link the same native library in every thread.
    assert_eq!(portable.remove("fn::compiled_color_module"), Some(0));
    assert_eq!(
        portable.get("ProgramRuntime::update_observed_with_opacities"),
        Some(&5)
    );
    // DOM readback can cross worker threads. Native renderers call these same
    // operations directly. Only the browser bridge has a trailing image-copy option.
    for name in ["prefer_cleaner_composition", "prefer_reference_composition"] {
        let direct = format!("ProgramRuntime::{name}");
        let asynchronous = portable
            .remove(&format!("{direct}_async"))
            .expect("browser renderer bridge");
        assert_eq!(portable.get(&direct), Some(&(asynchronous - 1)));
        assert_eq!(native.get(&direct), portable.get(&direct));
    }
    let missing = missing_operations(&portable, &native);
    assert!(
        missing.is_empty(),
        "native adapter has missing operations or divergent arity: {missing:?}"
    );

    // Не условие запуска теста: сравнение выше выполняется всегда. Apple CI
    // дополнительно сверяет этот вывод с символами реально собранного SDK.
    if let Some(path) = std::env::var_os("LABCOLORS_NATIVE_SURFACE_OUTPUT") {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("native inventory output must be a new writable file");
        serde_json::to_writer(
            file,
            &serde_json::json!({"schemaVersion": 1, "operations": native}),
        )
        .expect("native operation inventory must be serializable");
    }
}

#[test]
fn optional_material_and_priority_inputs_require_each_native_signature() {
    let wasm = syn::parse_file(
        r#"
        #[wasm_bindgen] pub fn load(bytes: Vec<u8>, legacy: Option<Vec<u32>>) {
            if legacy.is_some() { return Err("retired"); }
            compile(bytes)
        }
        #[wasm_bindgen] impl Runtime {
            pub fn update_with(&self, accept: Function, opacities: Option<Vec<f64>>, priority: Option<String>) {}
        }
    "#,
    )
    .expect("the optional WASM signature is valid Rust");
    let ffi = syn::parse_file(
        r#"
        #[uniffi::export] pub fn load(bytes: Vec<u8>) {}
        #[uniffi::export] impl Runtime {
            pub fn update_with(&self, accept: Host) {}
            pub fn update_with_opacities_and_host(&self, opacities: Map, accept: Host) {}
            pub fn update_with_priority_and_host(&self, opacities: Map, priority: Priority, accept: Host) {}
        }
    "#,
    )
    .expect("the native callback and material signatures are valid Rust");
    let mut portable = Surface::new();
    let mut native = Surface::new();
    exported_items(&wasm.items, "wasm_bindgen", &mut portable);
    exported_items(&ffi.items, "export", &mut native);
    assert_eq!(native, portable);
    for (name, arity) in &portable {
        let mut wrong = native.clone();
        wrong.insert(name.clone(), arity + 1);
        assert_eq!(missing_operations(&portable, &wrong), [name.as_str()]);
    }
}

#[test]
fn discovery_detects_added_operations_and_ignores_test_helpers() {
    let source = syn::parse_file(r#"
        #[wasm_bindgen] pub fn existing(value: u32) {}
        #[wasm_bindgen] impl Runtime { pub fn advance(&self, revision: u64) {} fn private(&self) {} }
        #[cfg(test)] mod tests { #[wasm_bindgen] pub fn fixture() {} }
        #[cfg(test)] #[wasm_bindgen] pub fn isolated_fixture() {}
        #[cfg(not(test))] #[wasm_bindgen] pub fn production() {}
    "#).expect("discovery fixture must be valid Rust");
    let mut found = Surface::new();
    exported_items(&source.items, "wasm_bindgen", &mut found);
    assert_eq!(
        found,
        Surface::from([
            ("fn::existing".to_string(), 1),
            ("Runtime::advance".to_string(), 1),
            ("fn::production".to_string(), 0)
        ])
    );
    let original = found.clone();
    let additional = syn::parse_file("#[wasm_bindgen] pub fn next_capability() {}")
        .expect("added-operation fixture must parse");
    exported_items(&additional.items, "wasm_bindgen", &mut found);
    assert_eq!(
        missing_operations(&found, &original),
        ["fn::next_capability"]
    );
    let mut changed_arity = original.clone();
    changed_arity.insert("fn::existing".into(), 2);
    assert_eq!(
        missing_operations(&original, &changed_arity),
        ["fn::existing"]
    );
    assert!(missing_operations(&original, &found).is_empty());
}
