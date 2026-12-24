# Setup and requirements

Installing, setup, re-running setup (`--reconfigure`) and demo mode are all in the [README's install section](../README.md#install-end-users), one copy so it can't drift from itself. Building from source is in [Running in dev](../README.md#running-in-dev).

## Pairing

Scanning the TV's code pairs a phone: the app sets a cookie in that browser and the phone stays paired across reloads, restarts of the app and `--reconfigure`, until the browser's data for the launcher is cleared. A phone that isn't paired gets the app's page and nothing else (it tells you to scan the code). A browser set to REFUSE cookies can't pair at all: it lands on the pairing screen again after every scan. A home-screen icon pairs itself when it's opened, and a phone paired by v1.11.0 or earlier pairs itself on its first load of the new version. The cookie belongs to one address, so a phone paired at the `.local` name and then pointed at the raw IP scans again.
