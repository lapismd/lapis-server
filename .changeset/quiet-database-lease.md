---
"@lapismd/lapis-server": patch
---

Release native database owner locks explicitly after teardown so cold vault and cache reopens do not remain busy because of inherited subprocess descriptors.
