# Automation (Android)

Tasker, MacroDroid, Automate and similar apps can change earbud settings with a broadcast.

Turn it on first: Settings › Automation. It is off by default. While it is on, any app on the phone can send these commands.

## Broadcast

| Field | Value |
|---|---|
| Action | `com.spizganed.quickbuds.action.SET` |
| Package | `com.spizganed.quickbuds` |
| Target | Broadcast receiver |

Android drops the broadcast without the package.

## Extras

All values are text. One broadcast can hold more than one extra.

| Extra | Values |
|---|---|
| `noise` | `off`, `trans` (transparency), `adapt` (adaptive), `low`, `med`, `high`, `smart` |
| `low_latency` | `on`, `off`, `toggle` |
| `touch_lock` | `on`, `off`, `toggle` |
| `eq` | A preset id (number) or the preset name as the app shows it |

- Earbuds with one noise cancelling level use `med`.
- A built-in preset name follows the app language. The name of your own preset does not.
- QuickBuds ignores a value your earbuds do not have.
- A setting that already has the value stays as it is.

## When it works

- The earbuds are connected.
- "Stay connected in background" is on, or the app is open.

QuickBuds writes ignored commands to the system log with the tag `BudsAutomation`.

## Tasker example

Turn low latency on:

1. Add the action System › Send Intent.
2. Action: `com.spizganed.quickbuds.action.SET`
3. Extra: `low_latency:on`
4. Package: `com.spizganed.quickbuds`
5. Target: Broadcast Receiver
