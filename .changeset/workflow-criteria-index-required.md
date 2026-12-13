---
"@lapismd/lapis-server": minor
---

Answer a workflow criteria preview made while the metadata index is not open with the typed `INDEX_REQUIRED` error code instead of a generic unsupported error, so clients can show guidance to select the index first. HTTP maps it to 409.
