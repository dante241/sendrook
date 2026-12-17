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

# MCP server notification when no window is focused.
assistant-mcp-notify-title = Sendrook
assistant-mcp-notify-body = { $client } wants to send { $request }
