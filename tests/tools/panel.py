#!/usr/bin/env python3
"""No field a YunoHost config panel saves shares a section with a button.
Run from the package root, as a tier-1 check:

    python3 -I tests/tools/panel.py

The webadmin's Save skips any section holding a button, so that section's
other fields reach scripts/config empty, a `bind = "null"` one as the word
`None`. Found in whoopy (its B-P-3). A field that only shows something
(`markdown`, `alert`, `display_text`, or `readonly = true`) saves nothing,
so it may sit beside the button.

Prints one line per section holding a button and exits 1 if any fails, or
if the panel holds no button at all: a package with none has no use for it.
"""

import sys
import tomllib

# A section's own keys, a table when translated (`name.en`), never a field.
SECTION_KEYS = {"name", "help", "services", "optional", "visible", "collapsed"}
SHOWN_ONLY = {"markdown", "alert", "display_text"}

with open("config_panel.toml", "rb") as f:
    panels = tomllib.load(f)

failed = total = 0
for panel_id, panel in panels.items():
    if not isinstance(panel, dict):
        continue
    for section_id, section in panel.items():
        if not isinstance(section, dict):
            continue
        options = {k: v for k, v in section.items() if isinstance(v, dict) and k not in SECTION_KEYS}
        buttons = [k for k, v in options.items() if v.get("type") == "button"]
        if not buttons:
            continue
        saved = [k for k, v in options.items() if k not in buttons
                 and v.get("type") not in SHOWN_ONLY and not v.get("readonly")]
        ok = not saved
        print(f"{'PASS' if ok else 'FAIL'} {panel_id}.{section_id}: no saved field beside {', '.join(buttons)}"
              + ("" if ok else f" ({', '.join(saved)})"))
        failed += not ok
        total += 1
if not total:
    print("FAIL no button found in config_panel.toml")
    failed = 1
print(f"{total - failed} of {total}")
sys.exit(1 if failed else 0)
