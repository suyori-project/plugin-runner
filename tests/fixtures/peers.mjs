// TLS news server and Discord's framed Unix socket protocol, test harness only.
import { readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { createServer as tlsServer } from "node:tls";

function nntp(socket, secret) {
  socket.on("error", () => socket.destroy());
  socket.write("201 news ready\r\n");
  let pending = "";
  let stage = 0;
  socket.on("data", (chunk) => {
    pending += chunk.toString("ascii");
    if (pending.length > 512) return socket.destroy();
    while (pending.includes("\r\n")) {
      const line = pending.slice(0, pending.indexOf("\r\n"));
      pending = pending.slice(line.length + 2);
      if (!stage && line === "AUTHINFO USER " + secret("news_user")) {
        stage = 1;
        socket.write("381 password required\r\n");
      } else if (stage === 1 && line === "AUTHINFO PASS " + secret("news_pass")) {
        stage = 2;
        socket.write("281 authenticated\r\n");
      } else if (stage !== 2) {
        return socket.end("481 denied\r\n");
      } else if (line === "QUIT") {
        return socket.end("205 closing\r\n");
      } else {
        const match = /^(STAT|BODY) <part([12])@news.test>$/.exec(line);
        if (!match) {
          socket.write("430 unavailable\r\n");
          continue;
        }
        const id = "<part" + match[2] + "@news.test>";
        if (match[1] === "STAT") {
          socket.write("223 0 " + id + "\r\n");
        } else {
          socket.write("222 0 " + id + "\r\n");
          socket.write(readFileSync("/peer/part" + match[2]));
          socket.write(".\r\n");
        }
      }
    }
  });
}

function discord(socket) {
  socket.on("error", () => socket.destroy());
  let pending = Buffer.alloc(0);
  let ready = false;
  function send(op, data) {
    const header = Buffer.alloc(8);
    header.writeUInt32LE(op);
    header.writeUInt32LE(data.length, 4);
    socket.write(Buffer.concat([header, data]));
  }
  socket.on("data", (chunk) => {
    pending = Buffer.concat([pending, chunk]);
    while (pending.length >= 8) {
      const op = pending.readUInt32LE();
      const size = pending.readUInt32LE(4);
      if (size > 65536) return socket.destroy();
      if (pending.length < size + 8) return;
      const data = pending.subarray(8, 8 + size);
      pending = pending.subarray(8 + size);
      if (!ready && op === 0) {
        const hello = JSON.parse(data.toString());
        if (hello.v !== 1 || hello.client_id !== "123456789012345678") return socket.destroy();
        ready = true;
        send(1, Buffer.from(JSON.stringify({
          cmd: "DISPATCH", evt: "READY", data: { v: 1, user: { id: "234567890123456789" } },
        })));
      } else if (ready && op === 3) {
        send(4, data);
      } else {
        return socket.destroy();
      }
    }
  });
}

export function startPeers(secret) {
  const key = readFileSync("/peer/server.key");
  const cert = readFileSync("/peer/server.pem");
  tlsServer({ key, cert }, (socket) => nntp(socket, secret)).listen(4563, "127.0.0.1");
  const path = "/ipc/discord-ipc-0";
  rmSync(path, { force: true });
  createServer(discord).listen(path);
}
