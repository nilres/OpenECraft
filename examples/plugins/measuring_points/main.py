"""Example external plugin of OpENECraft (protocol: docs/plugins.md): data of its own in the project.

A measuring point is a record on a page. The operation add_measuring_point makes one with the next number, and a page
that has measuring points cannot be deleted.
"""

import json
import sys

KIND = "measuring_points.point"

DESCRIPTION = {
    "record_kinds": [
        {
            "name": "point",
            "title": "Measuring point",
            "version": 1,
            "fields": {
                "label": {"title": "Label"},
                "page": {"title": "Page", "type": "object"},
                "limit": {"title": "Limit", "type": "number", "merge": "max"},
                "tags": {"title": "Tags", "type": "list", "merge": "union"},
            },
        }
    ],
    "operations": [
        {
            "name": "add_measuring_point",
            "title": "Add a measuring point",
            "help": "Adds a measuring point to a page and gives it the next number",
            "params": [
                {"name": "page", "kind": "str", "help": "Page name, e.g. 3"},
                {"name": "limit", "kind": "num", "required": False, "help": "Limit of the value"},
            ],
            "changes": ["point"],
        }
    ],
    "before_removal": [{"name": "page_with_points", "title": "Measuring points", "kinds": ["page"]}],
}


def points(project):
    return [r["fields"] for r in project.get("records", {}).values() if r.get("kind") == KIND]


def answer(request):
    method = request["method"]
    if method == "describe":
        return DESCRIPTION
    project = request["project"]
    if method == "apply":
        params = request["params"]
        page = next((p for p in project["pages"] if p.get("name") == params["page"]), None)
        if page is None:
            return {"error": "Unknown page: " + params["page"], "code": "not_found"}
        numbers = [int(p["label"][2:]) for p in points(project) if p.get("label", "")[2:].isdigit()]
        label = "MP{}".format(max(numbers, default=0) + 1)
        fields = {"label": label, "page": page["id"]}
        if "limit" in params:
            fields["limit"] = params["limit"]
        return {"records": [{"kind": "point", "fields": fields}], "result": {"label": label}}
    if method == "before_removal":
        gone = set(request["removed"].get("page", []))
        used = sorted(p.get("label", "") for p in points(project) if p.get("page") in gone)
        return {"refuse": "the page has the measuring points " + ", ".join(used)} if used else {}
    return {"error": "Unknown method: " + method}


if __name__ == "__main__":
    # The JSON is UTF-8 whatever the system's code page.
    request = json.loads(sys.stdin.buffer.read().decode("utf-8"))
    sys.stdout.buffer.write(json.dumps(answer(request), ensure_ascii=False).encode("utf-8"))
