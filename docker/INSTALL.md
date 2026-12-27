# Installing Tome

Needs Docker with Compose. Run everything in this directory.

1. Load the image: `docker load -i image.tar`
2. Create the settings: `cp .env.example .env && chmod 600 .env`, then edit `.env`.
   The notes directory must be a jj repo (`jj git init --colocate` in it, once).
3. Start: `docker compose up -d`
4. Check: `docker compose logs`. If it keeps restarting, the log says what's
   wrong with the notes directory.
5. Open the app. It shows "Access denied" and a code. Approve the device, then reload:

       docker compose exec tome tome devices allow CODE --name Laptop

   `tome devices` lists devices, and `tome devices revoke Laptop` removes one.

Installing the app on a phone and working offline need HTTPS, from a reverse
proxy that serves Tome at the root of its own host name and sends
`X-Forwarded-Proto` and `X-Forwarded-For`. For Traefik in another container,
uncomment the last section of `.env`; Traefik needs its Docker provider on. Approve devices at the address
you'll keep using: another host name counts as a new device.

**Upgrading:** unpack the new package over this directory (`.env` is kept), then
repeat steps 1 and 3. Notes and approved devices live in the notes directory.
If `.env` sets `TOME_VERSION`, remove it first, or that version keeps running.

**Going back:** earlier versions stay loaded. List them with `docker image ls tome`,
set `TOME_VERSION` in `.env` to one of the tags, and repeat step 3.
`docker compose exec tome tome --version` says which one is running.
Remove one you no longer need with `docker image rm tome:VERSION`.

**Upgrading from Tracker**, as Tome was called before: this is a new directory, and
a new container that would compete with the old one for the port and the notes.

1. In the old directory: `docker compose down`
2. Copy its `.env` here instead of step 2 above. If it sets `TRACKER_VERSION`, remove that line.
   Keep the host name: devices stay approved, and unsent edits are kept, only under the same address.
3. Go on with steps 1 and 3 above. Settings and approved devices are taken over on the first start.

To go back to a Tracker version, stop Tome, then rename `.tome` to `.tracker` and
`.jj/tome` to `.jj/tracker` in the notes directory.
