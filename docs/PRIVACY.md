# Privacy

Once a day, QuickBuds sends its platform, its version and a random install ID, and the number of the last reply it stored (0 if none), to a Cloudflare Worker.
The Worker counts active installs with it. The ID ties to no device, account or address. The app sends no earbud data.

The ID also lets the developer answer a report you sent. The answer comes back with the daily count. A problem report carries the same ID and is sent only when you send it. Its log starts with your phone or computer model, the system version, the earbud model and firmware, the app style and, on Android, whether the background service is on. Dev tools › Clear empties only the view: a report still holds the older lines (up to 512 KB), and "See what is sent" shows all of it. On Android, Settings › Count my install turns the daily count off
(then no reply can reach you). About › Privacy › Reset install ID forgets the ID. On the PC, delete the `app_id` key in `settings.json`.
A sent report shows as one line in the public `#report-feed` channel on the QuickBuds Discord: its number, the app
version and platform, the earbud model (only a model QuickBuds knows) and the category. What you wrote and the log stay private.
The Worker code is in [report-worker/](../report-worker).
