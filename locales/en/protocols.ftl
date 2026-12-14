# Request kinds and the GraphQL / realtime (WebSocket, SSE) editors.

request-kind-http = HTTP
request-kind-graphql = GraphQL
request-kind-websocket = WebSocket
request-kind-sse = Server-Sent Events
request-kind-grpc = gRPC
request-kind-mcp = MCP
request-kind-socketio = Socket.IO

graphql-tab-query = Query
graphql-tab-variables = Variables
graphql-tab-docs = Docs
graphql-run = Run
graphql-operation-label = Operation
graphql-completions-label = Completions
graphql-subscription-hint = Subscriptions run over WebSocket (graphql-ws)
graphql-subscribe = Subscribe
graphql-stop = Stop
graphql-ws-group = Subscription
graphql-ws-url = WebSocket URL
graphql-ws-url-placeholder = Same as the request URL (ws or wss)
graphql-ws-protocol = Protocol
graphql-ws-protocol-auto = Auto
graphql-ws-protocol-transport-ws = graphql-transport-ws
graphql-ws-protocol-legacy = graphql-ws (legacy)
graphql-ws-protocol-hint = graphql-ws is the legacy subscriptions-transport-ws protocol; graphql-transport-ws is the protocol of the graphql-ws library
graphql-ws-init = Init payload
# $json is the Variables object on one line.
graphql-foot-variables = Variables: { $json }
graphql-docs-load = Load Schema
graphql-docs-refetch = Refetch Schema
graphql-docs-caption = Schema loaded { $time } · { $types ->
    [one] { $types } type
   *[other] { $types } types
    }
graphql-docs-source = From introspection · { $types ->
    [one] { $types } type
   *[other] { $types } types
    }
graphql-docs-search = Search schema
graphql-docs-empty = No schema loaded
graphql-docs-no-results = No results

realtime-kind-websocket = WebSocket
realtime-kind-sse = SSE
realtime-kind-mqtt = MQTT
realtime-kind-socketio = Socket.IO
realtime-status-live = Live
realtime-status-connecting = Connecting
realtime-status-closed = Closed
realtime-connect = Connect
realtime-disconnect = Disconnect
realtime-summary = Connected { $duration } · { $count ->
    [one] { $count } message
   *[other] { $count } messages
    }
realtime-config-toggle = Headers, Auth, Settings
realtime-log-label = Messages
realtime-log-filter = Filter messages
realtime-log-all = All
realtime-log-sent = Sent
realtime-log-received = Received
realtime-log-clear = Clear
realtime-log-col-time = Time
realtime-log-col-message = Message
realtime-log-col-size = Size
# $agreed is yes when the server agreed to a subprotocol ($protocol), no otherwise.
realtime-log-open = { $agreed ->
        [yes] Connected · subprotocol { $protocol }
       *[no] Connected
    }
realtime-log-closed = Closed { $code } { $reason }
realtime-log-reconnect = Reconnecting (attempt { $attempt })
# $id is the Socket.IO ack id.
realtime-log-ack = ack { $id }
# $namespace is the Socket.IO namespace, $sid the session id the server gave.
realtime-log-sio-open = { $namespace } · sid { $sid }
realtime-composer-text = Text
realtime-composer-json = JSON
realtime-composer-binary = Binary
realtime-composer-saved = Saved messages
realtime-composer-save = Save current…
realtime-composer-send = Send
realtime-detail-title = Message
realtime-connection-title = Connection
realtime-connection-subprotocol = Subprotocol
realtime-connection-auth = Auth
# $owner is one of realtime-connection-auth-owner-*.
realtime-connection-auth-source = { $type } · { $owner }
realtime-connection-auth-owner-request = request
realtime-connection-auth-owner-folder = from folder
realtime-connection-auth-owner-collection = from collection
realtime-connection-ping = Ping every
realtime-connection-ping-unit = s
realtime-connection-reconnect = Reconnect automatically

sio-path = Path
sio-namespace = Namespace
sio-sid = Session ID
sio-auth = Auth payload
sio-event = Event
sio-event-placeholder = Event name
sio-args = Arguments (JSON array)
sio-ack = Ack
sio-listeners = Listeners
sio-listener-add = Add listener
