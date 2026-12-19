"""
plasmate_client.py - AWP v0.1 Python client

Start the server with plasmate serve --protocol awp and install websockets.

Usage:
    client = PlasmateClient("ws://127.0.0.1:9222")
    await client.connect()
    session = await client.create_session()
    await client.navigate(session, "https://example.com")
    som = await client.observe(session)
    print(json.dumps(som, indent=2))
"""

import argparse
import asyncio
import json
import uuid
import websockets


class PlasmateClient:
    def __init__(self, url: str = "ws://127.0.0.1:9222"):
        self.url = url
        self.ws = None
        self._pending = {}

    async def connect(self):
        self.ws = await websockets.connect(self.url)
        asyncio.create_task(self._reader())
        try:
            return await self._request("awp.hello", {
                "client_name": "plasmate-python",
                "client_version": "0.1.0",
                "awp_version": "0.1"
            }, timeout=5)
        except asyncio.TimeoutError as exc:
            await self.ws.close()
            raise RuntimeError(
                "No AWP handshake within 5 seconds. Check the server URL and "
                "start Plasmate with 'plasmate serve --protocol awp'."
            ) from exc

    async def create_session(self, **kwargs) -> str:
        result = await self._request("session.create", kwargs)
        return result["session_id"]

    async def close_session(self, session_id: str):
        return await self._request("session.close", {"session_id": session_id})

    async def navigate(self, session_id: str, url: str, timeout_ms: int = 15000):
        return await self._request("page.navigate", {
            "session_id": session_id,
            "url": url,
            "timeout_ms": timeout_ms
        })

    async def observe(self, session_id: str) -> dict:
        result = await self._request("page.observe", {"session_id": session_id})
        return result["som"]

    async def act(self, session_id: str, action: str, target: dict, value: str = None):
        intent = {"action": action, "target": target}
        if value is not None:
            intent["value"] = value
        return await self._request("page.act", {
            "session_id": session_id,
            "intent": intent
        })

    async def extract(self, session_id: str, fields: dict) -> dict:
        result = await self._request("page.extract", {
            "session_id": session_id,
            "fields": fields
        })
        return result["data"]

    async def _request(self, method: str, params: dict, *, timeout: float = 30) -> dict:
        msg_id = str(uuid.uuid4())[:8]
        msg = {"id": msg_id, "type": "request", "method": method, "params": params}
        future = asyncio.get_event_loop().create_future()
        self._pending[msg_id] = future
        try:
            await self.ws.send(json.dumps(msg))
            return await asyncio.wait_for(future, timeout=timeout)
        finally:
            self._pending.pop(msg_id, None)

    async def _reader(self):
        async for raw in self.ws:
            msg = json.loads(raw)
            if msg.get("type") == "response" and msg.get("id") in self._pending:
                future = self._pending[msg["id"]]
                if future.done():
                    continue
                if "error" in msg:
                    future.set_exception(
                        PlasmateError(msg["error"]["code"], msg["error"]["message"])
                    )
                else:
                    future.set_result(msg.get("result", {}))
            # Events (v0.2) would be handled here


class PlasmateError(Exception):
    def __init__(self, code: str, message: str):
        self.code = code
        super().__init__(f"[{code}] {message}")


# --- Quick test ---
DEFAULT_URL = "https://news.ycombinator.com"


async def main(port: int = 9222, url: str = DEFAULT_URL):
    client = PlasmateClient(f"ws://127.0.0.1:{port}")
    await client.connect()
    session = await client.create_session()

    nav = await client.navigate(session, url)
    print(f"Loaded {nav['url']} ({nav['html_bytes']} bytes HTML, {nav['pipeline_ms']}ms)")

    som = await client.observe(session)
    print(f"SOM: {som['meta']['som_bytes']} bytes, "
          f"{som['meta']['element_count']} elements, "
          f"{som['meta']['interactive_count']} interactive")

    links = await client.extract(session, {
        "stories": {"role": "link", "all": True, "props": ["text", "href"]}
    })
    for link in links.get("stories", [])[:5]:
        label = link.get("text") or link.get("href") or "(unlabeled link)"
        print(f"  - {label[:60]}")

    await client.close_session(session)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Run the local Plasmate AWP example.")
    parser.add_argument("--port", type=int, default=9222, help="Local AWP server port (default 9222)")
    parser.add_argument("--url", default=DEFAULT_URL,
                        help="Page to navigate to (default Hacker News)")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535:
        parser.error("--port must be between 1 and 65535")
    asyncio.run(main(args.port, args.url))
