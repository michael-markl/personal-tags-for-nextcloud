# Personal tags: Nextcloud app

Personal file tags for Nextcloud 33 and newer. See [../doc/design.md](../doc/design.md).

## Build

```bash
npm ci
npm run build
```

The build writes `js/` and `css/`, which the app loads; they are not committed.

To pack the built app into `build/personal_tags-<version>.tar.gz`, ready to extract into a
server's `apps/` directory:

```bash
sh scripts/package.sh
```

## Install for development

Link or copy this directory into the server's `apps/` or `custom_apps/` as `personal_tags`, then:

```bash
php occ app:enable personal_tags
```

## Tests

Frontend:

```bash
npm test
npm run typecheck
```

Backend, with a Nextcloud server checkout whose instance has the app enabled. The server's test
base class cleans the instance's data directory, so use an instance without data you need:

```bash
NEXTCLOUD_ROOT=/path/to/server /path/to/server/vendor-bin/phpunit/vendor/bin/phpunit -c phpunit.xml
```

`CONFIG_DIR` (relative to the server root) selects another configuration, for example one that
uses PostgreSQL or MariaDB.

Coding style:

```bash
NEXTCLOUD_ROOT=/path/to/server php /path/to/server/vendor-bin/cs-fixer/vendor/bin/php-cs-fixer fix
```
