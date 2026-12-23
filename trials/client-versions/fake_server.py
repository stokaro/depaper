"""A small server that answers like the start of the paperless API.

It exists for one question: what do clients do with the version that a server
reports? It serves the same synthetic data every time and changes only the
version. The field names come from the issues #25, #29, #81 and #186.

    python fake_server.py --version 3.6.3 --latest v0.2.0 --port 8000
"""

import argparse
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

TOKEN = "synthetic-token"

STATISTICS = {
    "documents_total": 3,
    "documents_inbox": 1,
    "inbox_tag": 1,
    "inbox_tags": [1],
    "document_file_type_counts": [{"mime_type": "application/pdf", "mime_type_count": 3}],
    "character_count": 1200,
    "tag_count": 1,
    "correspondent_count": 1,
    "document_type_count": 1,
    "storage_path_count": 0,
    "current_asn": 42,
}

TASK_STATES = {
    "redis_url": "", "redis_status": "OK", "redis_error": None,
    "celery_status": "OK", "celery_url": "", "celery_error": None,
    "index_status": "OK", "index_last_modified": "2026-12-01T10:00:00Z", "index_error": None,
    "classifier_status": "OK", "classifier_last_trained": "2026-12-01T10:00:00Z", "classifier_error": None,
    "sanity_check_status": "OK", "sanity_check_last_run": "2026-12-01T10:00:00Z", "sanity_check_error": None,
    "llmindex_status": "DISABLED", "llmindex_last_modified": None, "llmindex_error": None,
    "summary": {"days": 30, "total_count": 0, "pending_count": 0, "success_count": 0, "failure_count": 0},
}


def answers(version: str, own_version: str | None, latest: str) -> dict[str, object]:
    status = {
        "pngx_version": version,
        "server_os": "Linux",
        "install_type": "docker",
        "storage": {"total": 1000000000, "available": 500000000},
        "database": {
            "type": "postgresql", "url": "depaper", "status": "OK", "error": None,
            "migration_status": {"latest_migration": "synthetic", "unapplied_migrations": []},
        },
        "tasks": TASK_STATES,
    }
    settings = {"version": version, "app_title": None, "app_logo": None, "trash_delay": 30}
    if own_version:
        status["depaper_version"] = own_version
        settings["depaper_version"] = own_version
    return {
        "/api/": {"documents": "/api/documents/"},
        "/api/status/": status,
        "/api/statistics/": STATISTICS,
        "/api/ui_settings/": {
            "user": {"id": 1, "username": "tester", "is_staff": True, "is_superuser": True, "groups": []},
            "settings": settings,
            "permissions": ["view_document", "view_uisettings"],
        },
        "/api/remote_version/": {"version": latest, "update_available": True},
    }


def handler(version: str, own_version: str | None, latest: str) -> type[BaseHTTPRequestHandler]:
    known = answers(version, own_version, latest)

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:  # noqa: N802, the name is given by the base class
            path = urlsplit(self.path).path
            authorized = self.headers.get("Authorization") == f"Token {TOKEN}"
            print(f"request {path} accept={self.headers.get('Accept')} authorized={authorized}", flush=True)
            if not authorized:
                self.answer(401, {"detail": "synthetic: no valid credential"})
            elif path in known:
                self.answer(200, known[path], versioned=True)
            elif path.count("/") == 3 and path.startswith("/api/"):
                page = {"count": 0, "next": None, "previous": None, "results": []}
                if "version=9" in (self.headers.get("Accept") or ""):
                    page["all"] = []
                self.answer(200, page, versioned=True)
            else:
                self.answer(404, {"detail": "synthetic: unknown path"}, versioned=True)

        def answer(self, status: int, body: object, versioned: bool = False) -> None:
            data = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            if versioned:
                self.send_header("X-Api-Version", "10")
                self.send_header("X-Version", version)
                if own_version:
                    self.send_header("X-Depaper-Version", own_version)
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002
            pass

    return Handler


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True, help="the version in the four known places")
    parser.add_argument("--own-version", help="value of the additional header and field")
    parser.add_argument("--latest", default="v0.2.0", help="the newest release in /api/remote_version/")
    parser.add_argument("--port", type=int, default=8000)
    options = parser.parse_args()
    server = ThreadingHTTPServer(("0.0.0.0", options.port), handler(options.version, options.own_version, options.latest))
    server.serve_forever()
