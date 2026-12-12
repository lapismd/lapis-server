---
"@lapismd/lapis-server": patch
---

The hosted Terminal draws a Rex pane at the grid Rex holds for it as soon as the pane opens, so panes sized by Rex.app or another client no longer render at 80x24 with garbled prompts. Terminal 0.6.1 also takes control of a pane when it is focused so it fits and rewraps to the Lapis pane.
