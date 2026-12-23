"""Fills an empty paperless-ngx with synthetic objects of every kind.

It uses only the public interfaces: the REST API, the pages for signing in, and
mail. README.md in this directory explains how to run it.
"""

import base64
import hashlib
import hmac
import http.cookiejar
import json
import os
import re
import smtplib
import struct
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib
from email.message import EmailMessage

SERVER = "http://reference:8000"
PASSWORD = os.environ["REFERENCE_PASSWORD"]


class Client:
    """Sends requests as one user, with a password, a token or a session."""

    def __init__(self, user=None, token=None):
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(self.jar)
        )
        self.headers = {"Accept": "application/json; version=10"}
        if token:
            self.headers["Authorization"] = f"Token {token}"
        elif user:
            pair = base64.b64encode(f"{user}:{PASSWORD}".encode()).decode()
            self.headers["Authorization"] = f"Basic {pair}"

    def send(self, method, path, body=None, files=None, form=None):
        headers = dict(self.headers)
        data = None
        if files is not None:
            data, headers["Content-Type"] = multipart(body or {}, files)
        elif form is not None:
            data = urllib.parse.urlencode(form).encode()
        elif body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        url = path if path.startswith("http") else SERVER + path
        request = urllib.request.Request(url, data, headers, method=method)
        try:
            with self.opener.open(request) as answer:
                content = answer.read()
                kind = answer.headers.get("Content-Type", "")
                self.address = answer.geturl()
        except urllib.error.HTTPError as error:
            # Only the status, because a page about an error can contain code.
            small = error.headers.get("Content-Type", "").startswith("application/json")
            reason = error.read().decode() if small and error.code < 500 else ""
            sys.exit(f"{method} {path} answers {error.code} {reason}")
        return json.loads(content) if "json" in kind and content else content

    def get(self, path):
        return self.send("GET", path)

    def post(self, path, body=None, **options):
        return self.send("POST", path, body, **options)

    def patch(self, path, body=None, **options):
        return self.send("PATCH", path, body, **options)

    def delete(self, path):
        return self.send("DELETE", path)

    def upload(self, name, content, **fields):
        """Imports a file and returns the ID of the new document."""
        fields = {key: json.dumps(value) if isinstance(value, dict) else value for key, value in fields.items()}
        return finish(self.post("/api/documents/post_document/", fields, files={"document": (name, content)}))

    def token(self, name):
        for cookie in self.jar:
            if cookie.name == name:
                return cookie.value
        return None


def multipart(fields, files):
    boundary = "boundary-of-the-parts"
    lines = []
    for name, values in fields.items():
        for value in values if isinstance(values, list) else [values]:
            lines += [f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode()]
    for name, (file_name, content) in files.items():
        head = f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"; filename="{file_name}"\r\n'
        lines += [head.encode(), b"Content-Type: application/octet-stream\r\n\r\n", content, b"\r\n"]
    lines.append(f"--{boundary}--\r\n".encode())
    return b"".join(lines), f"multipart/form-data; boundary={boundary}"


CODE_39 = {
    "D": "000110010", "E": "100011000", "P": "001010010", "A": "100001001",
    "R": "100000110", "1": "100100001", "2": "001100001", "*": "010010100",
}


def pdf(pages, barcode=None):
    """A PDF with one line of text on each page, and a Code 39 on the first."""
    objects = ["<< /Type /Catalog /Pages 2 0 R >>", None, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    kids = []
    for number, text in enumerate(pages):
        drawing = f"BT /F1 14 Tf 60 760 Td ({text}) Tj ET\n"
        if barcode and number == 0:
            x = 60
            for sign in f"*{barcode}*":
                for index, wide in enumerate(CODE_39[sign]):
                    width = 6 if wide == "1" else 2
                    if index % 2 == 0:
                        drawing += f"{x} 600 {width} 80 re f\n"
                    x += width
                x += 2
        objects.append(f"<< /Length {len(drawing)} >>\nstream\n{drawing}endstream")
        objects.append(
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {len(objects)} 0 R "
            "/Resources << /Font << /F1 3 0 R >> >> >>"
        )
        kids.append(f"{len(objects)} 0 R")
    objects[1] = f"<< /Type /Pages /Kids [{' '.join(kids)}] /Count {len(kids)} >>"
    out = b"%PDF-1.4\n"
    offsets = []
    for number, content in enumerate(objects, 1):
        offsets.append(len(out))
        out += f"{number} 0 obj\n{content}\nendobj\n".encode()
    start = len(out)
    out += f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode()
    out += b"".join(f"{offset:010} 00000 n \n".encode() for offset in offsets)
    return out + f"trailer << /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n".encode()


def png(width, height):
    """A gray picture without text."""
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    row = b"\0" + b"\xd0" * width
    header = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    density = struct.pack(">IIB", 5906, 5906, 1)
    return (
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"pHYs", density)
        + chunk(b"IDAT", zlib.compress(row * height)) + chunk(b"IEND", b"")
    )


def one_time_code(secret):
    """The code of RFC 6238 for the current time."""
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    digest = hmac.new(key, struct.pack(">Q", int(time.time()) // 30), hashlib.sha1).digest()
    offset = digest[-1] & 15
    return f"{(struct.unpack('>I', digest[offset:offset + 4])[0] & 0x7FFFFFFF) % 1000000:06}"


def rights(users=(), groups=(), change_users=(), change_groups=()):
    return {
        "view": {"users": list(users), "groups": list(groups)},
        "change": {"users": list(change_users), "groups": list(change_groups)},
    }


admin = Client("admin")


def finish(task):
    """Waits for the end of a task. Without an error, it returns the document."""
    while True:
        for found in admin.get(f"/api/tasks/?task_id={task}")["results"]:
            if found["status"] == "success":
                return found["related_document_ids"][0]
            if found["status"] == "failure":
                return None
        time.sleep(0.5)


TYPES = ["document", "tag", "correspondent", "documenttype", "storagepath", "savedview", "note", "customfield", "sharelink"]


def new(resource, /, **fields):
    return admin.post(f"/api/{resource}/", fields)["id"]


# Users and groups.
readers = new("groups", name="Readers", permissions=[f"view_{kind}" for kind in TYPES] + ["view_uisettings", "add_uisettings"])
office = new("groups", name="Büro", permissions=["add_document", "change_document", "delete_document", "view_document", "add_token"])
anna = new(
    "users", username="anna", password=PASSWORD, first_name="Anna", last_name="Muster", email="anna@example.test",
    groups=[readers, office], user_permissions=[f"{action}_{kind}" for kind in TYPES for action in ("add", "change", "delete")],
)
bert = new("users", username="bert", password=PASSWORD, groups=[readers], user_permissions=["view_logentry"], is_staff=True)
gone = new("users", username="former", password=PASSWORD, is_active=False)
tina = new("users", username="tina", password=PASSWORD, email="tina@example.test", is_superuser=True)
new("users", username="nobody")
as_anna = Client("anna")
as_bert = Client("bert")
for user in ("admin", "anna"):
    Client().post("/api/token/", {"username": user, "password": PASSWORD})

# Objects that documents refer to. Two owners use the same name, and names
# differ only in case.
inbox = new("tags", name="Inbox", color="#1f78b4", is_inbox_tag=True, matching_algorithm=0)
bank = new("tags", name="Bank", match="bank statement", matching_algorithm=2, owner=None)
bank_lower = new("tags", name="bank", matching_algorithm=6, owner=None)
account = new("tags", name="Konto 😀", parent=bank, color="#FF00aa")
closed = new("tags", name="Geschlossen", parent=account)
private = new("tags", name="Bank", is_insensitive=False, match="^a+$", matching_algorithm=4, owner=anna)
acme = new("correspondents", name="Äcme & Söhne", match="acme", owner=None)
city = new("correspondents", name="City Hall", set_permissions=rights([anna], [readers], [anna]))
invoice = new("document_types", name="Invoice", owner=None)
letter = new("document_types", name="Letter", owner=anna, set_permissions=rights([bert]))
archive = new("storage_paths", name="Archive", path="archive/{{ correspondent }}/{{ title }}", owner=None)
other_path = new("storage_paths", name="Other", path="{{ title }}", owner=bert)
fields = {}
for kind in ("string", "longtext", "url", "date", "boolean", "integer", "float", "documentlink"):
    fields[kind] = new("custom_fields", name=f"A {kind}", data_type=kind)
fields["monetary"] = new("custom_fields", name="Amount", data_type="monetary", extra_data={"default_currency": "EUR"})
options = [{"label": "Paid", "id": "aaaaaaaaaaaaaaaa"}, {"label": "Öpen"}]
fields["select"] = new("custom_fields", name="State", data_type="select", extra_data={"select_options": options})

# The configuration.
admin.patch("/api/config/1/", {
    "app_title": "Archive of the test", "pages": 3, "deskew": False, "rotate_pages_threshold": 11.5, "output_type": "pdfa-2",
    "user_args": '{"optimize": 1}', "barcode_tag_mapping": '{"TAG:(.*)": "\\\\g<1>"}', "llm_api_key": PASSWORD,
    "remote_ocr_mode": "workflow_only",
})
admin.patch("/api/config/1/", {}, files={"app_logo": ("logo.png", png(16, 16))})

# Workflows. They act on the documents that come later.
new("workflows", name="New documents", order=1, enabled=True, triggers=[
    {"type": 2, "filter_filename": "*workflow*", "filter_has_tags": [], "matching_algorithm": 0},
], actions=[
    {"type": 1, "assign_title": "{{ doc_title }} by workflow", "assign_tags": [bank], "assign_correspondent": acme,
     "assign_document_type": invoice, "assign_storage_path": archive, "assign_owner": anna, "assign_view_users": [bert],
     "assign_view_groups": [readers], "assign_change_users": [bert], "assign_change_groups": [office],
     "assign_custom_fields": [fields["string"], fields["integer"]],
     "assign_custom_fields_values": {str(fields["string"]): "by workflow", str(fields["integer"]): 7}},
    {"type": 2, "remove_tags": [inbox], "remove_correspondents": [city], "remove_document_types": [letter],
     "remove_storage_paths": [other_path], "remove_owners": [bert], "remove_custom_fields": [fields["url"]],
     "remove_view_users": [anna], "remove_view_groups": [office], "remove_change_users": [anna], "remove_change_groups": [readers]},
])
new("workflows", name="Everything", order=-1, enabled=False, triggers=[
    {"type": 1, "sources": [1, 3], "filter_path": "*/in/*", "filter_filename": "*.pdf"},
    {"type": 3, "matching_algorithm": 4, "match": "a.c", "is_insensitive": False, "filter_has_tags": [bank, account],
     "filter_has_all_tags": [bank], "filter_has_not_tags": [inbox], "filter_has_correspondent": acme,
     "filter_has_document_type": invoice, "filter_has_storage_path": archive, "filter_has_any_correspondents": [acme, city],
     "filter_has_not_correspondents": [city], "filter_has_any_document_types": [invoice],
     "filter_has_not_document_types": [letter], "filter_has_any_storage_paths": [archive],
     "filter_has_not_storage_paths": [other_path],
     "filter_custom_field_query": json.dumps([fields["integer"], "gt", 5])},
    {"type": 4, "schedule_offset_days": -7, "schedule_is_recurring": True, "schedule_recurring_interval_days": 30,
     "schedule_date_field": "custom_field", "schedule_date_custom_field": fields["date"]},
    {"type": 5},
], actions=[
    {"type": 3, "email": {"subject": "New: {{ doc_title }}", "body": "Hello", "to": "a@example.test,b@example.test", "include_document": True}},
    {"type": 4, "webhook": {"url": "http://hook.example.test/", "use_params": True, "as_json": True,
                            "params": {"title": "{{ doc_title }}"}, "headers": {"X-Key": PASSWORD}}},
    {"type": 5, "passwords": [PASSWORD, "second"]},
    {"type": 6},
    {"type": 7},
    {"type": 8, "ai_suggestion_fields": ["title", "tags"], "ai_create_missing": True},
    {"type": 2, "remove_all_tags": True, "remove_all_owners": True, "remove_all_permissions": True, "remove_all_custom_fields": True,
     "remove_all_correspondents": True, "remove_all_document_types": True, "remove_all_storage_paths": True},
])

# Documents.
statement = pdf(["Bank statement of the year", "Second page"], barcode="PAPER12")
first = admin.upload("Kontoauszug März.pdf", statement, title="Kontoauszug März", created="2024-03-31", correspondent=acme,
                     document_type=invoice, tags=[bank, account], archive_serial_number=41)
picture = admin.upload("photo.png", png(1240, 1754), title="Picture", created="2023-05-05", storage_path=archive)
text = as_anna.upload("note.txt", "Größe: 5 m²\n".encode(), title="A text", created="1999-12-31")
copy = admin.upload("copy.pdf", statement, title="Kontoauszug März", created="2024-04-30")
by_workflow = admin.upload("for the workflow.txt", b"workflow", title="Letter")
removed = admin.upload("trash.txt", b"in the trash", title="In the trash", archive_serial_number=77)
long_gone = admin.upload("gone.txt", b"deleted for good", title="Deleted for good")
values = {
    "string": "Text ü", "longtext": "Line 1\nLine 2", "url": "https://example.test/a?b=c", "date": "2024-02-29", "boolean": False,
    "integer": -5, "float": 1.5, "documentlink": [picture, text], "monetary": "USD-12.50",
    "select": admin.get(f"/api/custom_fields/{fields['select']}/")["extra_data"]["select_options"][1]["id"],
}
admin.patch(f"/api/documents/{first}/", {"custom_fields": [{"field": fields[kind], "value": value} for kind, value in values.items()]})
admin.patch(f"/api/documents/{copy}/", {"custom_fields": [{"field": fields[kind], "value": None} for kind in values if kind != "documentlink"]})
admin.patch(f"/api/documents/{picture}/", {"owner": anna, "set_permissions": rights([bert], [readers], [], [office])})
admin.patch(f"/api/documents/{first}/", {"title": "Kontoauszug März 2024", "document_type": letter})

# Versions: three were added, and the second one is in the trash.
versions = []
for number in (1, 2, 3):
    content = pdf([f"Version {number} of the text"] * number)
    versions.append(finish(admin.post(f"/api/documents/{first}/update_version/", {"version_label": f"Version {number}"},
                                          files={"document": (f"v{number}.pdf", content)})))
found = {entry["version_index"]: entry["id"] for entry in admin.get(f"/api/documents/{first}/")["versions"]}
admin.delete(f"/api/documents/{first}/versions/{found[2]}/")
admin.patch(f"/api/documents/{first}/versions/{found[3]}/", {"version_label": None})

# Notes, share links and bundles.
admin.post(f"/api/documents/{first}/notes/", {"note": "First note 😀"})
Client("tina").post(f"/api/documents/{first}/notes/", {"note": "**bold**", "format": "markdown"})
admin.post("/api/share_links/", {"document": first, "expiration": None, "file_version": "original"})
as_anna.post("/api/share_links/", {"document": picture, "expiration": "2030-01-01T00:00:00+02:00", "file_version": "archive"})
admin.post("/api/share_links/", {"document": removed, "expiration": "2020-01-01T00:00:00Z"})
bundle = admin.post("/api/share_link_bundles/", {"document_ids": [first, picture], "expiration_days": 3650, "file_version": "archive"})
while admin.get(f"/api/share_link_bundles/{bundle['id']}/")["status"] in ("pending", "processing"):
    time.sleep(0.5)

# The trash.
admin.post(f"/api/documents/{removed}/notes/", {"note": "On a deleted document"})
admin.delete(f"/api/documents/{removed}/")
admin.delete(f"/api/documents/{long_gone}/")
admin.post("/api/trash/", {"action": "empty", "documents": [long_gone]})

# Saved views with every rule, and the preferences of two users.
rules = [{"rule_type": number, "value": "true"} for number in range(51)]
rules += [{"rule_type": 3, "value": None}, {"rule_type": 6, "value": "2"}, {"rule_type": 6, "value": "1"}]
view = new("saved_views", name="All rules", filter_rules=rules, sort_field="created", sort_reverse=True, page_size=50,
           display_mode="smallCards", display_fields=["title", "tag", f"custom_field_{fields['integer']}"], icon="bank")
view_of_anna = as_anna.post("/api/saved_views/", {"name": "Plain", "filter_rules": [], "set_permissions": rights([bert])})["id"]
admin.post("/api/ui_settings/", {"settings": {
    "language": "de-de", "dark_mode": {"enabled": "true"}, "unknown": {"key": [1, None]},
    "saved_views": {"dashboard_views_visible_ids": [view], "sidebar_views_visible_ids": [view, view_of_anna]},
    "permissions": {"default_owner": anna, "default_view_users": [bert]},
}})
as_anna.post("/api/ui_settings/", {"settings": {"documentListSize": 25}})

# Mail. The names of the accounts are unique, the rules cover every action.
imap = new("mail_accounts", name="Test mail", imap_server="mail", imap_port=3143, imap_security=1, username="box@example.test",
           password=PASSWORD, character_set="UTF-8")
new("mail_accounts", name="Provider", imap_server="imap.example.test", imap_port=993, imap_security=2, username="p@example.test",
    password=PASSWORD, is_token=True, account_type=2, expiration="2030-01-01T00:00:00Z", owner=anna)
common = {"account": imap, "folder": "INBOX"}
new("mail_rules", name="Attachments", order=1, action=3, filter_subject="Invoice", assign_tags=[bank], assign_correspondent_from=4,
    assign_correspondent=city, assign_document_type=letter, **common)
for number, action in ((2, 1), (3, 2), (4, 4), (5, 5)):
    new("mail_rules", name=f"Rule {number}", order=-number, action=action, action_parameter="Done", enabled=False,
        maximum_age=0, consumption_scope=min(number, 3), pdf_layout=number - 1, attachment_type=2, assign_title_from=2,
        filter_from="a@example.test", filter_attachment_filename_exclude="*.zip", stop_processing=True, owner=bert, **common)
for subject, attachment in (("Invoice 1", b"First mail"), ("Invoice 2", None)):
    message = EmailMessage()
    message["From"], message["To"], message["Subject"] = "a@example.test", "box@example.test", subject
    message["Date"] = "Mon, 01 Dec 2025 10:00:00 +0100"
    message.set_content("Text of the mail")
    if attachment:
        message.add_attachment(attachment, maintype="text", subtype="plain", filename="mail.txt")
    with smtplib.SMTP("mail", 3025) as smtp:
        smtp.send_message(message)
admin.post(f"/api/mail_accounts/{imap}/process/")
while admin.get("/api/processed_mail/")["count"] < 2:
    time.sleep(1)

# Templates that read zones of a page.
new("ocr_templates", name="Form", match="invoice", source_width=1240, source_height=1754, sample_document=picture, enabled=False,
    combine_formats={str(fields["string"]): "No. {Number}"}, zones=[
        {"name": "Number", "target": "custom_field", "custom_field": fields["string"], "page": -1, "x": 10, "y": 20,
         "width": 300, "height": 40, "transform": "numeric", "validation_regex": "^[0-9]+$", "order": 2},
        {"name": "Day", "target": "created", "x": 0, "y": 0, "width": 100, "height": 50, "transform": "date",
         "date_format": "%d.%m.%Y", "zone_source_width": 620, "zone_source_height": 877},
    ])

# A second factor. The user of an authenticator app needs a session.
with_code = Client(token=Client().post("/api/token/", {"username": "tina", "password": PASSWORD})["token"])
offer = with_code.get("/api/profile/totp/")
answer = with_code.post("/api/profile/totp/", {"secret": offer["secret"], "code": one_time_code(offer["secret"])})
assert answer["success"]

# An account that comes from the identity provider. The page has a form that
# asks for a confirmation.
person = Client()
start = "/accounts/oidc/test/login/"
person.get(start)
person.send("POST", start, form={"csrfmiddlewaretoken": person.token("csrftoken")})
assert person.address.startswith(f"{SERVER}/dashboard"), person.address

# A task that a user has seen. No task fails here: the reference stores parts
# of its program with a failed task.
seen = admin.get("/api/tasks/")["results"][-1]["id"]
admin.post("/api/tasks/acknowledge/", {"tasks": [seen]})
print("filled")
