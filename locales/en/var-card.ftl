# Variable card: hover or click a {{token}} to see where its value comes from, edit it or add a missing one.
# Prompt and secret texts reuse `template-prompt-hint` and `template-secret-hint` (template.ftl).

var-card-label = Variable { $name }
var-card-source = From
var-card-value = Value
var-card-empty = Empty value
var-card-save = Save
var-card-undefined = Not defined
var-card-scope = Add to
var-card-add = Add Variable

# Where a variable's value comes from (its layer).
var-card-layer-global = Globals
var-card-layer-collection = Collection
var-card-layer-folder = Folder
var-card-layer-environment = Environment
var-card-layer-env_file = .env file
var-card-layer-prompt = Asked when sending
var-card-layer-override = This request
var-card-layer-data = Data file
var-card-layer-local = This machine

# Tokens without a stored value.
var-card-dynamic = Generated each time the request is sent.
var-card-env = Read from the system environment when sending. Its value is not shown.
var-card-response = Taken from the response of { $name } when sending.

# Turning selected text into a variable.
var-card-selection-title = Add to Environment
var-card-name = Variable name
var-card-name-invalid = Start with a letter or _, then letters, digits, _, . or -.
var-card-name-exists = { $name } already exists there. Its value will be replaced.
var-card-menu-add = Add to Environment…
