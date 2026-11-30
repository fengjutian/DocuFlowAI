; The things that JavaScript defines.
;
; The variables are here too, but only the ones that are not inside a
; function: a variable of a function is a local thing, and a list of the
; symbols of a project is not a list of the local variables of every
; function in it.

(function_declaration) @definition.function
(generator_function_declaration) @definition.function
(class_declaration) @definition.class
(method_definition) @definition.method
(variable_declarator) @definition.variable
