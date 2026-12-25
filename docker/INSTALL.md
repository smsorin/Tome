# Installing Tracker

Needs Docker with Compose. Run everything in this directory.

1. Load the image: `docker load -i image.tar`
2. Create the settings: `cp .env.example .env && chmod 600 .env`, then edit `.env`.
   The notes directory must be a jj repo (`jj git init --colocate` in it, once).
3. Start: `docker compose up -d`
4. Check: `docker compose logs`. If it keeps restarting, the log says what's
   wrong with the notes directory.
5. Open the app. It shows "Access denied" and a code. Approve the device, then reload:

       docker compose exec tracker tracker devices allow CODE --name Laptop

   `tracker devices` lists devices, and `tracker devices revoke Laptop` removes one.

Installing the app on a phone and working offline need HTTPS, from a reverse
proxy that serves Tracker at the root of its own host name and sends
`X-Forwarded-Proto` and `X-Forwarded-For`. For Traefik in another container,
uncomment the last section of `.env`; Traefik needs its Docker provider on. Approve devices at the address
you'll keep using: another host name counts as a new device.

**Upgrading:** unpack the new package over this directory (`.env` is kept), then
repeat steps 1 and 3. Notes and approved devices live in the notes directory.
If `.env` sets `TRACKER_VERSION`, remove it first, or that version keeps running.

**Going back:** earlier versions stay loaded. List them with `docker image ls tracker`,
set `TRACKER_VERSION` in `.env` to one of the tags, and repeat step 3.
`docker compose exec tracker tracker --version` says which one is running.
Remove one you no longer need with `docker image rm tracker:VERSION`.
