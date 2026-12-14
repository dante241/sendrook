# The MCP client editor: transport, capabilities, call form, result and the JSON-RPC log.

mcp-transport-stdio = stdio
mcp-transport-http = Streamable HTTP
mcp-transport = Transport
mcp-capabilities = Capabilities
mcp-connect = Connect
mcp-restart = Restart
mcp-disconnect = Disconnect
mcp-status-connected = { $transport } · connected
mcp-status-connecting = Connecting
mcp-status-closed = Closed
mcp-cap-tools = Tools
mcp-cap-resources = Resources
mcp-cap-prompts = Prompts
mcp-filter-tools = Filter tools
mcp-call-tool = Call Tool
mcp-read-resource = Read Resource
mcp-get-prompt = Get Prompt
mcp-field-type = { $type }
mcp-field-required = required
mcp-field-default = default { $value }
mcp-result = Result
mcp-log = JSON-RPC
mcp-log-count = { $count ->
    [one] 1 message
   *[other] { $count } messages
  }
mcp-confirm-title = Run { $tool }?
mcp-confirm-body = This tool can change data on the server.
mcp-confirm-run = Run
mcp-env = Environment
mcp-cwd = Working directory
mcp-command-placeholder = Command that starts the server, e.g. npx -y @modelcontextprotocol/server-filesystem ./
mcp-url-placeholder = Server URL, e.g. http://localhost:3000/mcp
mcp-filter-resources = Filter resources
mcp-filter-prompts = Filter prompts
mcp-empty-connect = Connect to list what the server offers.
mcp-empty-entry = Select an entry to call it.
mcp-field-missing = Fill in this field.
mcp-field-json-invalid = Not valid JSON.
mcp-result-error = Error
mcp-log-col-method = Method
mcp-log-col-id = id
mcp-log-col-ms = ms
mcp-log-result = result · { $key }
mcp-log-error = error · { $code }
