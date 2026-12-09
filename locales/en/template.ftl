# Template tokens ({{…}}) in the request editor. The undefined-variable text reuses `template-undefined` (errors.ftl).

template-prompt-hint = Asked when sending

template-kv-prompt = Prompt
template-kv-prompt-label = Ask for { $name } when sending

# Hover of a secret variable token: never its value.
template-secret-hint = Secret variable { $name }, value hidden

# Quick fix of a plain-text secret (`secret.plaintext`); the warning text itself is `secret-plaintext` (errors.ftl).
template-leak-fix-title = Move into a secret variable
template-leak-fix-name = Variable name
template-leak-fix-scope = Store in
template-leak-fix-apply = Move to Secret Variable
