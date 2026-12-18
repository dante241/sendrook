# The Assistant panel: provider, set-up states, the composer, the preview of what is sent, the reply and its cards.

assistant-title = Assistant
assistant-provider-label = Provider
assistant-provider-gateway = Gateway · { $host }
assistant-provider-anthropic = Claude · your key
assistant-provider-openai = OpenAI-compatible · your key
assistant-provider-ollama = Local model (Ollama)
assistant-provider-off = Off
assistant-question-label = Question
assistant-question-placeholder = Ask about this request or response…
assistant-include-body = Include response body
assistant-review = Review and Send
assistant-send = Send
assistant-cancel = Cancel
assistant-stop = Stop
assistant-preview-before = What will be sent to { $provider }
assistant-preview-after = What was sent to { $provider }
assistant-preview-caption = Secrets and auth were masked. Nothing is sent until you press Send.
assistant-preview-masked = { $count ->
    [one] { $count } value was masked.
   *[other] { $count } values were masked.
    }
assistant-preview-show-json = Show request JSON
assistant-preview-endpoint = Endpoint
assistant-preview-model = Model
assistant-preview-headers = Headers
assistant-preview-details = Request details
assistant-add-request = Add to Request
assistant-copy = Copy
assistant-open-draft = Open as Draft
assistant-add-tests = Add to Tests
assistant-off-title = The assistant is off
assistant-off-body = No Sendrook server; your data goes straight to the provider, and only when you press Send.
assistant-no-key-title = No API key for { $provider }
assistant-setup = Set Up in Settings…
assistant-explain-question = Explain this error
assistant-check-pass = Pass
assistant-check-fail = Fail
assistant-check-none = Not evaluated
assistant-col-target = Target
assistant-col-op = Check
assistant-col-expected = Expected

# Provider names inside sentences ({ $provider }).
assistant-name-gateway = gateway
assistant-name-anthropic = Claude
assistant-name-openai = OpenAI
assistant-name-ollama = Ollama

# MCP server card under the panel: address, state, hint ({ $port } is a string, without separators).
assistant-mcp-title = MCP server
assistant-mcp-address = 127.0.0.1:{ $port } · trusted workspaces only
assistant-mcp-off = Off
assistant-mcp-off-hint = AI apps can't reach Sendrook
assistant-mcp-idle = No client connected
assistant-mcp-hint = Asks you before it sends any request
assistant-mcp-connected = Connected: { $client }
assistant-mcp-activity = Activity…

# MCP server activity sheet.
assistant-mcp-activity-title = MCP activity
assistant-mcp-activity-empty = No calls yet
assistant-mcp-activity-done = Done
assistant-mcp-col-time = Time
assistant-mcp-col-client = Client
assistant-mcp-col-tool = Tool
assistant-mcp-col-workspace = Workspace
assistant-mcp-col-request = Request
assistant-mcp-col-outcome = Outcome
assistant-mcp-col-status = Status
assistant-mcp-col-ms = ms
assistant-mcp-outcome =
    { $outcome ->
        [ok] OK
        [denied] Denied
        [timeout] Timed out
        [cancelled] Cancelled
       *[error] Error
    }

# MCP server permission question before a send.
assistant-mcp-ask-title = { $client } wants to send a request
assistant-mcp-ask-workspace = Workspace: { $workspace }
assistant-mcp-ask-environment = Environment: { $environment }
assistant-mcp-ask-unsaved = Unsaved changes
assistant-mcp-ask-allow = Allow
assistant-mcp-ask-deny = Deny

# MCP server notification when no window is focused.
assistant-mcp-notify-title = Sendrook
assistant-mcp-notify-body = { $client } wants to send { $request }

# Agent mode.
assistant-agent-client = Sendrook Assistant
assistant-agent-toggle = Agent
assistant-agent-toggle-tooltip = Let the assistant use your workspace tools
assistant-agent-new = New conversation
assistant-agent-continue = Continue
assistant-agent-review-title = Send tool results to { $provider }
assistant-agent-step-list_workspaces = Listed workspaces
assistant-agent-step-list_collections = Listed requests in { $workspace }
assistant-agent-step-get_request = Read { $request }
assistant-agent-step-send_request = Sent { $request } → { $status }
assistant-agent-step-running = Working…
assistant-agent-waiting-allow = Waiting for your answer…
assistant-agent-step-denied = Denied by you
assistant-agent-step-cancelled = Stopped
assistant-agent-details = Details
assistant-agent-step-unknown_tool = Unknown tool { $tool }
assistant-agent-step-invalid_params = The tool input was not valid: { $message }
