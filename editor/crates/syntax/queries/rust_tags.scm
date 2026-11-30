; The things that Rust defines.
;
; Only the definitions are here. A call is not a definition: the list of the
; symbols of a project is a list of the places where things are made, and one
; place is one entry however often it is called.
;
; The name of a definition is read from its `name` field, so the capture is on
; the whole definition and not on the name.

(function_item) @definition.function
(function_signature_item) @definition.function
(struct_item) @definition.struct
(enum_item) @definition.enum
(enum_variant) @definition.variant
(trait_item) @definition.trait
(mod_item) @definition.module
(type_item) @definition.type
(const_item) @definition.constant
(static_item) @definition.constant
(macro_definition) @definition.macro
