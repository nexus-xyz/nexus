"""What a session on a machine of cloud-image-check.sh talks to instead of Nexus and GitHub, all on this machine.

    python3 cloud-image-check-standin.py FOLDER

- Port 47800: Gateway. It gives a made-up git credential, as Gateway does for a session's push, and answers model calls
  with the command a message names as run: `COMMAND`, step after step until its output says WORK DONE, then a closing line.
  The call that names a session gets a name.
  Anything else is not found, as for a machine whose Gateway has that part off.
- Port 47801: GitHub over https, reached as a proxy (`http.proxy`), so git and the host's credential helper see the real
  name `github.com` and no request can leave the machine. It serves FOLDER/repo.git to who brings the credential and
  answers 401 to anyone else. The public repositories that FOLDER/public names, one `owner/name` a line, are fetched from
  the real GitHub, without the made-up credential. Nothing can be pushed there.

FOLDER/credential is the made-up credential, made here. FOLDER/standin.log has one line per request: never its body.
For a command whose last word names the work, it also has what the host told that agent of the project's setup.
"""

import base64
import http.client
import json
import os
import re
import secrets
import socket
import ssl
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FOLDER = os.path.abspath(sys.argv[1])
# `any` as the second argument: free ports, for a computer that runs other programs too. Both go to the file `ports`.
GATEWAY, GITHUB = (0, 0) if sys.argv[2:] == ["any"] else (47800, 47801)
TERMINAL = "mcp__nexus_app__terminal_run"
REPOSITORY = "mcp__nexus_app__get_repository"
# The name that the model gives a session. cloud-image-check-session.py looks for it.
NAMED = "Check how a session gets its name"
# What the host tells an agent of the project's setup (nexus-workbench's `behind.rs`), and the word for it in the log.
SETUP = [
    ("runs", "The project's setup still runs in the background."),
    ("ended", "The project's setup ended."),
    ("failed", "The project's setup failed."),
    ("cut", "so the setup was cut off."),
]


def at(name):
    return os.path.join(FOLDER, name)


def log(*words):
    with open(at("standin.log"), "a") as file:
        print(f"{time.time():.1f}", *words, file=file)


def prepare():
    os.makedirs(FOLDER, mode=0o700, exist_ok=True)
    if not os.path.exists(at("credential")):
        with open(at("credential"), "w") as file:
            file.write("made-up-" + secrets.token_hex(16))
    if not os.path.exists(at("cert.pem")):
        subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=github.com",
             "-addext", "subjectAltName=DNS:github.com", "-keyout", at("key.pem"), "-out", at("cert.pem")],
            check=True, capture_output=True,
        )  # fmt: skip
    if not os.path.exists(at("repo.git")):
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", at("repo.git")], check=True)
        subprocess.run(["git", "-C", at("repo.git"), "config", "http.receivepack", "true"], check=True)
        subprocess.run(["git", "-C", at("repo.git"), "config", "uploadpack.allowFilter", "true"], check=True)
    with open(at("credential")) as file:
        return file.read()


CREDENTIAL = prepare()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def body(self):
        if "chunked" in (self.headers.get("transfer-encoding") or ""):
            whole = b""
            while size := int(self.rfile.readline().split(b";")[0], 16):
                whole += self.rfile.read(size)
                self.rfile.readline()
            self.rfile.readline()
            return whole
        return self.rfile.read(int(self.headers.get("content-length") or 0))

    def reply(self, status, body, headers=()):
        self.send_response(status)
        for name, value in headers:
            self.send_header(name, value)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def json(self, status, value):
        self.reply(status, json.dumps(value).encode(), [("content-type", "application/json")])


def words(content):
    return content if isinstance(content, str) else " ".join(b.get("text", "") for b in content if b.get("type") == "text")


class Gateway(Handler):
    def do_GET(self):
        path = self.path.split("?")[0]
        body = self.body()
        if re.fullmatch(r"/v1/cloud/machines/[^/]+/git-credential", path):
            repo = json.loads(body).get("repo")
            log("gateway: a credential for", repo)
            try:
                with open(at("refused")) as file:
                    if repo in file.read().split():
                        return self.json(403, {"error": {"type": "permission_error", "code": "forbidden", "message": "you cannot reach this repository"}})
            except OSError:
                pass
            return self.json(200, {"repo": "check/project", "username": "x-access-token", "password": CREDENTIAL})
        if re.fullmatch(r"/v1/cloud/machines/[^/]+/setup-token", path):
            log("gateway: a token for the clone")
            return self.json(200, {"token": CREDENTIAL})
        if path == "/v1/agents/sessions" and self.command == "POST":
            log("gateway: a session opened")
            return self.json(200, {"id": "ses_check"})
        if path in ("/v1/agents/sessions/ses_check/token", "/v1/agents/tools-token"):
            log("gateway: a key for the agent")
            return self.json(200, {"token": "nxa_made_up_for_the_image_check", "tools": True, "expiresAt": "2099-01-01T00:00:00Z"})
        if path.endswith("/messages"):
            return self.model(json.loads(body))
        log("gateway: no", self.command, path)
        self.json(404, {"error": {"type": "not_found_error", "code": "not_found", "message": "not on this stand-in"}})

    do_POST = do_PUT = do_PATCH = do_DELETE = do_GET

    def model(self, ask):
        messages = ask.get("messages", [])
        tools = len(ask.get("tools", []))
        # What the person last asked to run, again and again until its output says it is done. The host may add words of its
        # own right behind the person's.
        command, steps, done = None, 0, False
        # The repository the person last asked to fetch, and what the tool answered.
        fetch, answered = None, None
        for message in messages:
            content = message["content"]
            if message["role"] != "user":
                continue
            if found := re.search(r"fetch: `([^`]*)`", words(content)):
                command, fetch, answered = None, found.group(1), None
            elif found := re.search(r"run: `([^`]*)`", words(content)):
                command, fetch, steps, done = found.group(1).strip(), None, 0, False
            elif fetch and isinstance(content, list) and (results := [b for b in content if b.get("type") == "tool_result"]):
                text = results[-1].get("content") or ""
                answered = {"text": text if isinstance(text, str) else words(text), "error": bool(results[-1].get("is_error"))}
            elif isinstance(content, list) and any(b.get("type") == "tool_result" for b in content):
                steps, done = steps + 1, "WORK DONE" in json.dumps(content)
        # Claude Code may name a tool in its prompt and load its schema only when the agent asks for it.
        if REPOSITORY in json.dumps(ask):
            log("model: get_repository is offered")
        if fetch and answered and tools:
            log("model: fetch answered:", json.dumps(answered))
        told = [word for word, text in SETUP if text in json.dumps(messages)]
        if command and told and tools:
            log("model:", command.split()[-1], "was told of the setup:", *told)
        wanted = fetch is not None and answered is None and tools > 0
        run = command is not None and tools > 0 and not done and steps < 400
        log(f"model: {len(messages)} messages, {tools} tools, answers", f"with step {steps + 1}" if run else "with text")
        if wanted:
            run = True
            arguments = {"repository": fetch}
            block = {"type": "tool_use", "id": "toolu_" + secrets.token_hex(8), "name": REPOSITORY, "input": {}}
            delta = {"type": "input_json_delta", "partial_json": json.dumps(arguments)}
        elif run:
            # The host gives its agents this tool in place of their own shell.
            arguments = {"command": f"{command} {steps + 1}", "request_id": "rq-" + secrets.token_hex(4)}
            block = {"type": "tool_use", "id": "toolu_" + secrets.token_hex(8), "name": TERMINAL, "input": {}}
            delta = {"type": "input_json_delta", "partial_json": json.dumps(arguments)}
        else:
            block = {"type": "text", "text": ""}
            text = "the work ended" if tools else "<block>no</block>"
            # The call that names a session (nexus-workbench's titler.rs). It has no tools.
            if not tools and "You name coding sessions" in json.dumps(ask.get("system")):
                log("model: names the session")
                text = NAMED
            delta = {"type": "text_delta", "text": text}
        stop = "tool_use" if run else "end_turn"
        message = {"id": "msg_" + secrets.token_hex(8), "type": "message", "role": "assistant", "model": ask.get("model"),
                   "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}  # fmt: skip
        if not ask.get("stream"):
            whole = dict(block, input=arguments) if run else {"type": "text", "text": delta["text"]}
            return self.json(200, dict(message, content=[whole], stop_reason=stop))
        events = [
            {"type": "message_start", "message": dict(message, content=[])},
            {"type": "content_block_start", "index": 0, "content_block": block},
            {"type": "content_block_delta", "index": 0, "delta": delta},
            {"type": "content_block_stop", "index": 0},
            {"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": None}, "usage": {"output_tokens": 1}},
            {"type": "message_stop"},
        ]
        body = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode()
        self.reply(200, body, [("content-type", "text/event-stream")])


def public(path, query):
    """Whether this asks to read a repository that FOLDER/public names."""
    try:
        with open(at("public")) as file:
            names = file.read().split()
    except OSError:
        return False
    found = re.fullmatch(r"/([\w.-]+/[\w.-]+?)(?:\.git)?/(info/refs|git-upload-pack)", path)
    return bool(found) and found[1] in names and (found[2] == "git-upload-pack" or query == "service=git-upload-pack")


class GitHub(Handler):
    """github.com for one repository: git's own server program behind a check of the credential."""

    def do_CONNECT(self):
        if self.path != "github.com:443":
            log("github: refused a way to", self.path)
            return self.reply(403, b"")
        self.send_response(200)
        self.end_headers()
        self.wfile.flush()
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        context.load_cert_chain(at("cert.pem"), at("key.pem"))
        try:
            with context.wrap_socket(self.connection, server_side=True) as inner:
                GitHub(inner, self.client_address, self.server)
        except (ssl.SSLError, OSError) as error:
            log("github: connection ended:", type(error).__name__)
        self.close_connection = True

    def do_GET(self):
        path, _, query = self.path.partition("?")
        body = self.body()
        kind, _, given = (self.headers.get("authorization") or "").partition(" ")
        good = kind.lower() == "basic" and base64.b64decode(given).decode(errors="replace") == f"x-access-token:{CREDENTIAL}"
        log("github:", self.command, path.rsplit("/", 1)[-1], query, "with the credential" if good else "refused: no credential")
        if not good:
            return self.reply(401, b"", [("www-authenticate", 'Basic realm="GitHub"')])
        if public(path, query):
            return self.fetched(body)
        inside = path.removeprefix("/check/project.git")
        if inside == path:
            return self.reply(404, b"")
        env = {"PATH": os.environ["PATH"], "GIT_PROJECT_ROOT": at("repo.git"), "GIT_HTTP_EXPORT_ALL": "1", "PATH_INFO": inside,
               "QUERY_STRING": query, "REQUEST_METHOD": self.command, "REMOTE_USER": "check", "CONTENT_LENGTH": str(len(body)),
               "CONTENT_TYPE": self.headers.get("content-type") or "", "HTTP_CONTENT_ENCODING": self.headers.get("content-encoding") or "",
               "GIT_PROTOCOL": self.headers.get("git-protocol") or ""}  # fmt: skip
        out = subprocess.run(["git", "http-backend"], input=body, capture_output=True, env=env, check=False).stdout
        head, _, body = out.partition(b"\r\n\r\n")
        headers = [tuple(line.split(": ", 1)) for line in head.decode().splitlines() if ": " in line]
        status = next((int(value.split()[0]) for name, value in headers if name == "Status"), 200)
        self.reply(status, body, [pair for pair in headers if pair[0] not in ("Status", "Content-Length")])

    do_POST = do_GET

    def fetched(self, body):
        """The answer of the real GitHub, passed on as it comes, so a clone takes the time it takes there."""
        passed = ("accept", "accept-encoding", "content-encoding", "content-type", "git-protocol", "user-agent")
        headers = {name: value for name in passed if (value := self.headers.get(name))}
        far = http.client.HTTPSConnection("github.com", timeout=60)
        try:
            far.request(self.command, self.path, body or None, headers)
            answer = far.getresponse()
            self.send_response(answer.status)
            for name in ("content-type", "content-encoding", "cache-control"):
                if value := answer.getheader(name):
                    self.send_header(name, value)
            self.send_header("transfer-encoding", "chunked")
            self.end_headers()
            while part := answer.read1(1 << 16):
                self.wfile.write(b"%x\r\n%b\r\n" % (len(part), part))
            self.wfile.write(b"0\r\n\r\n")
        finally:
            far.close()


class Server(ThreadingHTTPServer):
    daemon_threads = True
    address_family = socket.AF_INET


if __name__ == "__main__":
    log("started")
    github, gateway = Server(("127.0.0.1", GITHUB), GitHub), Server(("127.0.0.1", GATEWAY), Gateway)
    with open(at("ports.part"), "w") as file:
        file.write(f"{gateway.server_port} {github.server_port}\n")
    os.replace(at("ports.part"), at("ports"))
    threading.Thread(target=github.serve_forever, daemon=True).start()
    gateway.serve_forever()
