#!/usr/bin/env node
// MCP server over stdio for tests. No dependencies.
// node files-mcp.mjs --era modern|legacy|legacy-silent|legacy-32602 [--version <v>] [--endless-pages]
// stdout carries only one-line JSON-RPC messages; diagnostics go to stderr.
import { createInterface } from "node:readline";

const args = process.argv.slice(2);
const flag = (name) => {
  const at = args.indexOf(name);
  return at >= 0 ? args[at + 1] : undefined;
};
const era = flag("--era") ?? "legacy";
const version = flag("--version") ?? "2025-11-25";
const endlessPages = args.includes("--endless-pages");
const modern = era === "modern";

if (!["modern", "legacy", "legacy-silent", "legacy-32602"].includes(era)) {
  process.stderr.write(`unknown era ${era}\n`);
  process.exit(2);
}

const MODERN_VERSION = "2026-07-28";
const VERSION_KEY = "io.modelcontextprotocol/protocolVersion";
const SERVER_INFO = { name: "files-mcp", version: "1.0.0" };
const CAPABILITIES = { tools: {}, resources: {}, prompts: {} };

const schema = (properties, required = []) => ({ type: "object", properties, required });
const TOOLS_PAGE_1 = [
  {
    name: "read_file",
    description: "Read a workspace file",
    inputSchema: schema({ path: { type: "string" } }, ["path"]),
    annotations: { readOnlyHint: true },
  },
  {
    name: "search_files",
    description: "Find files by glob pattern",
    inputSchema: {
      type: "object",
      properties: {
        pattern: { type: "string" },
        contains: { type: "string" },
        limit: { type: "integer", default: 20 },
      },
      required: ["pattern"],
    },
  },
  {
    name: "write_file",
    description: "Write a workspace file",
    inputSchema: schema({ path: { type: "string" }, content: { type: "string" } }, ["path", "content"]),
    annotations: { destructiveHint: true },
  },
  {
    name: "list_dir",
    description: "List a directory",
    inputSchema: schema({ path: { type: "string" } }),
  },
];
const TOOLS_PAGE_2 = [
  {
    name: "echo_env",
    description: "Value of an environment variable",
    inputSchema: schema({ name: { type: "string" } }, ["name"]),
  },
  {
    name: "slow",
    description: "Reports progress for 5 seconds",
    inputSchema: schema({}),
  },
];
const RESOURCES = [
  { uri: "file:///fixtures/readme.md", name: "readme.md", mimeType: "text/markdown", text: "# Fixtures\n" },
  { uri: "file:///fixtures/dev.env.yaml", name: "dev.env.yaml", mimeType: "application/yaml", text: "name: dev\n" },
  // The 8-byte PNG signature.
  { uri: "file:///fixtures/logo.png", name: "logo.png", mimeType: "image/png", blob: "iVBORw0KGgo=" },
];
const PROMPTS = [
  {
    name: "summarize",
    description: "Summarize a topic",
    arguments: [{ name: "topic", description: "What to summarize", required: true }],
  },
  {
    name: "review",
    description: "Review a file",
    arguments: [{ name: "file", description: "File to review", required: false }],
  },
];

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
const log = (line) => process.stderr.write(`${line}\n`);
const text = (value, isError = false) => ({ content: [{ type: "text", text: value }], isError });

class RpcError {
  constructor(code, message) {
    this.code = code;
    this.message = message;
  }
}

let endlessPage = 0;
const running = new Map(); // request id (JSON) -> interval of a running `slow`

function callTool(id, params) {
  const input = params.arguments ?? {};
  switch (params.name) {
    case "read_file":
      return text(`contents of ${input.path ?? ""}`);
    case "search_files":
      if (!input.pattern) return text("pattern is empty", true);
      return text("environments/dev.env.yaml\nenvironments/prod.env.yaml");
    case "write_file":
      if (modern) return { resultType: "input_required", inputRequests: { confirm: { method: "elicitation/create" } } };
      return text(`wrote ${input.path ?? ""}`);
    case "list_dir":
      return text("collections/\nenvironments/\nprotos/");
    case "echo_env":
      return text(process.env[input.name] ?? "<unset>");
    case "slow":
      slow(id, params._meta?.progressToken);
      return undefined;
    default:
      throw new RpcError(-32602, "Unknown tool");
  }
}

function slow(id, token) {
  const key = JSON.stringify(id);
  const started = Date.now();
  let progress = 0;
  const timer = setInterval(() => {
    progress += 1;
    if (token !== undefined) {
      send({ method: "notifications/progress", params: { progressToken: token, progress, total: 25 } });
    }
    if (Date.now() - started >= 5000) {
      clearInterval(timer);
      running.delete(key);
      send({ id, result: text("done") });
    }
  }, 200);
  running.set(key, timer);
}

function cancel(params) {
  const key = JSON.stringify(params?.requestId);
  const timer = running.get(key);
  if (timer === undefined) return;
  clearInterval(timer);
  running.delete(key);
  log(`cancelled ${params.requestId}`);
}

function listTools(cursor) {
  if (endlessPages) {
    endlessPage += 1;
    const tool = { name: `t${endlessPage}`, inputSchema: schema({}) };
    return { tools: [tool], nextCursor: `c${endlessPage}` };
  }
  return cursor === "p2" ? { tools: TOOLS_PAGE_2 } : { tools: TOOLS_PAGE_1, nextCursor: "p2" };
}

function readResource(uri) {
  const found = RESOURCES.find((resource) => resource.uri === uri);
  if (!found) throw new RpcError(-32002, "Resource not found");
  const { name, ...contents } = found;
  return { contents: [contents] };
}

function getPrompt(name, input = {}) {
  switch (name) {
    case "summarize":
      if (!input.topic) throw new RpcError(-32602, "Missing required argument topic");
      return {
        description: "Summarize a topic",
        messages: [{ role: "user", content: { type: "text", text: `Summarize ${input.topic}` } }],
      };
    case "review":
      return {
        description: "Review a file",
        messages: [{ role: "user", content: { type: "text", text: `Review ${input.file ?? "the changes"}` } }],
      };
    default:
      throw new RpcError(-32602, "Unknown prompt");
  }
}

// The result of a request, `undefined` when the answer comes later, or a thrown `RpcError`.
function answer(id, method, params) {
  if (modern && params?._meta?.[VERSION_KEY] === undefined) {
    throw new RpcError(-32022, "Missing protocol version");
  }
  switch (method) {
    case "server/discover":
      if (modern) return { supportedVersions: [MODERN_VERSION], serverInfo: SERVER_INFO, capabilities: CAPABILITIES };
      if (era === "legacy-silent") return undefined;
      if (era === "legacy-32602") throw new RpcError(-32602, "Invalid params");
      throw new RpcError(-32601, "Method not found");
    case "initialize":
      if (modern) throw new RpcError(-32601, "Method not found");
      return { protocolVersion: version, serverInfo: SERVER_INFO, capabilities: CAPABILITIES };
    case "ping":
      return {};
    case "tools/list":
      return listTools(params?.cursor);
    case "tools/call":
      return callTool(id, params ?? {});
    case "resources/list":
      return { resources: RESOURCES.map(({ uri, name, mimeType }) => ({ uri, name, mimeType })) };
    case "resources/read":
      return readResource(params?.uri);
    case "prompts/list":
      return { prompts: PROMPTS };
    case "prompts/get":
      return getPrompt(params?.name, params?.arguments);
    default:
      throw new RpcError(-32601, "Method not found");
  }
}

function onNotification(method, params) {
  if (method === "notifications/cancelled") return cancel(params);
  if (method === "notifications/initialized" && !modern) {
    send({ id: "s1", method: "ping" });
    send({
      id: "s2",
      method: "sampling/createMessage",
      params: { messages: [{ role: "user", content: { type: "text", text: "Hi" } }], maxTokens: 16 },
    });
  }
}

function onLine(line) {
  if (!line.trim()) return;
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    send({ id: null, error: { code: -32700, message: "Parse error" } });
    return;
  }
  const { id, method, params } = message;
  if (method === undefined) {
    // An answer to one of our requests.
    log(`client answered ${id} ${JSON.stringify(message.result ?? message.error)}`);
    return;
  }
  if (id === undefined) {
    onNotification(method, params);
    return;
  }
  try {
    const result = answer(id, method, params);
    if (result !== undefined) send({ id, result });
  } catch (error) {
    if (!(error instanceof RpcError)) throw error;
    send({ id, error: { code: error.code, message: error.message } });
  }
}

createInterface({ input: process.stdin }).on("line", onLine).on("close", () => process.exit(0));
log("files-mcp ready");
