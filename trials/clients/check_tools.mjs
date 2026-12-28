import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createInterface } from "node:readline";
import { setTimeout as wait } from "node:timers/promises";

const [site, username, sample] = process.argv.slice(2);
assert(site === "http://reference:8000" || /^http:\/\/127\.0\.0\.1:[0-9]+$/.test(site));
const data = (await readFile(sample)).toString("base64");

async function signIn() {
  for (let attempt = 0; attempt < 110; attempt++) {
    const response = await fetch(site + "/api/token/", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, password: process.env.TEST_PASSWORD }),
      redirect: "error",
      signal: AbortSignal.timeout(10000),
    }).catch(() => undefined);
    if (response?.ok) return (await response.json()).token;
    if (response && response.status < 500) throw new Error("Test sign-in failed");
    await wait(1000);
  }
  throw new Error("Test server did not start");
}

const token = await signIn();
assert(token);

const child = spawn("paperless-ngx-mcp", ["--profile", "full"], {
  stdio: ["pipe", "pipe", "ignore"],
  timeout: 240_000,
  env: {
    PATH: process.env.PATH,
    HOME: process.env.HOME,
    PAPERLESS_URL: site,
    PAPERLESS_API_KEY: token,
  },
});
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
let sequence = 0;
function send(message) {
  child.stdin.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");
}

async function ask(method, params) {
  const id = ++sequence;
  send({ id, method, params });
  for (;;) {
    const { value, done } = await lines.next();
    if (done) throw new Error("The client stopped");
    const reply = JSON.parse(value);
    if (reply.id !== id) continue;
    if (reply.error) throw new Error("Protocol error " + reply.error.code);
    return reply.result;
  }
}

async function call(name, args = {}) {
  const result = await ask("tools/call", { name, arguments: args });
  console.log(name);
  if (result.isError) throw new Error("Client reported a failure in " + name);
  const piece = result.content[0];
  if (piece.type === "resource") return piece.resource.blob;
  if (name === "list_documents" && piece.text === "No documents found") {
    return { count: 0 };
  }
  return JSON.parse(piece.text);
}

try {
  const hello = await ask("initialize", {
    protocolVersion: "2025-06-18", capabilities: {},
    clientInfo: { name: "trial", version: "1" },
  });
  assert.equal(hello.serverInfo.version, "3.6.1");
  send({ method: "notifications/initialized" });
  assert.equal((await call("list_documents")).count, 0);
  assert.equal((await call("list_saved_views")).count, 0);
  const upload = await call("post_document", {
    filename: "sample.pdf", file: data, title: "Greenhouse service",
    poll: true, poll_timeout_seconds: 180,
  });
  assert.equal(upload.status, "success");
  const id = upload.document_id;
  assert(Number.isSafeInteger(id) && id > 0);
  const documents = await call("list_documents");
  assert.equal(documents.count, 1);
  assert.equal(documents.results[0].id, id);
  assert.equal(documents.results[0].title, "Greenhouse service");

  const deadline = Date.now() + 30000;
  for (;;) {
    const found = await call("search_documents", { query: "Marlowe" });
    if (found.results?.[0]?.id === id) break;
    if (Date.now() >= deadline) throw new Error("Unable to find the test upload");
    await wait(1000);
  }
  const file = await call("download_document", { id, original: true });
  assert(file === data, "Original download differs");

  await call("create_document_note", { id, note: "Pump checked" });
  const notes = await call("list_document_notes", { id });
  assert.equal(notes[0].note, "Pump checked");
  await call("create_saved_view", {
    name: "Greenhouse", sort_field: "added", sort_reverse: true,
    filter_rules: [{ rule_type: 20, value: "Marlowe" }],
  });
  const views = await call("list_saved_views");
  assert.equal(views.results[0].name, "Greenhouse");
  assert.equal(views.results[0].filter_rules[0].value, "Marlowe");

  const field = await call("create_custom_field", { name: "Building", data_type: "string" });
  await call("update_document", {
    id, title: "Greenhouse inspection",
    custom_fields: [{ field: field.id, value: "Orchard" }],
  });
  const changed = await call("get_document", { id, fields: ["id", "title", "custom_fields"] });
  assert.equal(changed.id, id);
  assert.equal(changed.title, "Greenhouse inspection");
  assert.deepEqual(changed.custom_fields, [{ field: field.id, name: "Building", value: "Orchard" }]);
  console.log("All checks passed");
} finally {
  child.stdin.end();
  child.kill();
}
