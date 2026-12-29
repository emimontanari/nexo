# Nexo — Plataforma de RR.HH. en Rust

[![CI](https://github.com/emimontanari/nexo/actions/workflows/ci.yml/badge.svg)](https://github.com/emimontanari/nexo/actions/workflows/ci.yml)

MVP de una plataforma de recursos humanos **100% Rust**: Axum + Leptos (SSR + hidratación WASM) + SQLx sobre PostgreSQL + Tailwind CSS. Funcionalmente inspirada en el catálogo de módulos de Humand y visualmente en ithreexglobal.com/es.

> Backlog vivo de ideas y siguientes pasos: [ROADMAP.md](ROADMAP.md)

## Módulos

- Acceso con roles: admin (RR.HH.), líder y colaborador
- Legajo digital + organigrama
- Vacaciones y permisos con aprobaciones
- Control de asistencia (fichaje web) + turnos
- Comunicación interna: muro (posts, reacciones, comentarios) y noticias institucionales
- Cultura: reconocimientos entre pares con puntos canjeables y celebraciones
- Landing pública

## Requisitos

- Rust 1.100+ con el target `wasm32-unknown-unknown`
- Docker (para PostgreSQL)
- `cargo-leptos`

## Puesta en marcha

```bash
docker compose up -d db   # PostgreSQL en localhost:5433
cargo leptos serve        # http://127.0.0.1:3050
```

Alternativa manual del binario (sin watcher): `LEPTOS_SITE_ADDR=127.0.0.1:3050 ./target/debug/nexo`.

Las migraciones se aplican automáticamente al iniciar el servidor.

## Configuración

El servidor lee variables de entorno y las valida al arrancar ([`src/config.rs`](src/config.rs)): ante un valor inválido imprime `nexo: invalid configuration: <motivo>` y termina con código 1, sin conectarse a la base. El proceso no carga archivos `.env` por su cuenta: exportá las variables (por ejemplo `set -a; . ./.env; set +a`, con un `.env` local que git ignora) o pasalas desde el orquestador. Un valor vacío cuenta como no definido; un valor que no es UTF-8 válido es un error. Los números (tamaño del pool, prefijos CIDR) van solo en dígitos decimales (sin `+`).

| Variable               | Default                                                            | Descripción |
| ---------------------- | ------------------------------------------------------------------ | ----------- |
| `NEXO_ENV`             | `dev`                                                              | Entorno: `dev` o `prod`. |
| `DATABASE_URL`         | dev: `postgres://nexo:nexo@localhost:5433/nexo`; **prod: obligatoria** | URL de PostgreSQL (`postgres://` o `postgresql://`). |
| `NEXO_DB_POOL_SIZE`    | `8`                                                                | Conexiones máximas del pool (1–1000). |
| `NEXO_COOKIE_SECURE`   | dev: `false`; prod: `true`                                         | Atributo `Secure` de la cookie de sesión, y la cabecera `Strict-Transport-Security` (`true`/`false`). Activalo si servís dev por HTTPS; en prod solo desactivalo si no hay HTTPS (el servidor lo advierte en el log). |
| `NEXO_TRUSTED_PROXIES` | vacío (ningún proxy)                                               | IPs/CIDRs separados por coma de los reverse proxies de confianza: idealmente las direcciones exactas (`172.18.0.1, 192.168.1.10`) o un CIDR estrecho que contenga solo proxies (`10.0.1.0/28`). Solo si el peer TCP es uno de ellos, el rate-limit de login toma la IP del cliente de `X-Forwarded-For` (la entrada no confiable más a la derecha; las de la izquierda las escribe el cliente y se ignoran). De esos mismos proxies se aceptan también `X-Forwarded-Host` y `X-Forwarded-Proto`, con los que el control de origen sabe a qué dirección entró la persona (si `NEXO_PUBLIC_URL` está vacía). Sin esta variable las tres cabeceras se ignoran siempre. Un rango `/0` (`0.0.0.0/0`, `::/0`) se rechaza; un rango IPv4-mapeado (`::ffff:10.0.1.0/124`) equivale a su rango IPv4. |
| `NEXO_PUBLIC_URL`      | vacía                                                              | Dirección con la que la gente entra al sitio, sin ruta (`https://nexo.example.com`, `http` o `https`). La usan dos cosas. `nexo setup` imprime con ella el enlace completo (ver [Puesta en marcha de una empresa](#puesta-en-marcha-de-una-empresa)); sin ella, solo la ruta. Y el control de origen: si está puesta, solo se aceptan cambios (ingresar incluido) enviados desde esa dirección, y desde cualquier otra se responde 403; sin ella, se comparan con la dirección a la que llegó el pedido. |
| `NEXO_DEMO_PASSWORD`   | `nexo-demo123`                                                     | Contraseña de las cuentas demo (solo dev; se usa tal cual, sin recortar espacios). |
| `NEXO_VERSION`         | `dev`                                                              | Versión (release) que reporta el proceso en el log de arranque y en `nexo version`. La fija la imagen a partir del build arg `GIT_SHA` (ver [Release y rollback](#release-y-rollback)); no hace falta definirla a mano. Es solo informativa: nunca frena el arranque (vacía o no UTF-8 = `dev`). |

La dirección y el resto de los ajustes de Leptos se leen como siempre (`LEPTOS_SITE_ADDR`, `[package.metadata.leptos]` en `Cargo.toml`).

En `prod` el seed demo **nunca** corre (ni siquiera con la organización demo vacía) y la cookie de sesión sale con `Secure`. La cookie siempre lleva `HttpOnly`, `SameSite=Lax` y `Path=/`, también al borrarse en el logout. Detrás de un proxy, configurá `NEXO_TRUSTED_PROXIES`: si no, todos los clientes comparten la IP del proxy en el rate-limit de login.

> **No confíes en rangos amplios** (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fd00::/8`): cualquier host de ese rango que llegue al servidor sin pasar por el proxy (otro contenedor, otra máquina de la red) podría mandar un `X-Forwarded-For` falso y elegir con qué IP lo cuenta el rate-limit de login. Listá solo las direcciones de tus proxies, o el CIDR más chico que las contenga.

## Producción con Docker

El [`Dockerfile`](Dockerfile) es multi-stage: un builder con el toolchain de `rust-toolchain.toml` (1.100.1), el target `wasm32-unknown-unknown` y `cargo-leptos` fijado (0.3.11, binario oficial verificado por SHA-256; descarga wasm-bindgen, wasm-opt y el CLI de Tailwind) corre `cargo leptos build --release`; la imagen final (`debian:trixie-slim`, usuario sin privilegios `nexo`, uid 10001) solo lleva el binario y `target/site` (JS/WASM/CSS). Las migraciones van embebidas en el binario y se aplican al arrancar. La imagen fija `NEXO_ENV=prod`, `LEPTOS_SITE_ADDR=0.0.0.0:8080` y `LEPTOS_SITE_ROOT=/app/site`.

```bash
TAG="$(git rev-parse --short HEAD)"
docker build --build-arg GIT_SHA="$TAG" -t "nexo:$TAG" .
# Con poca memoria para el builder (p. ej. colima con 2 GiB), un job de rustc por cargo:
docker build --build-arg CARGO_BUILD_JOBS=1 --build-arg GIT_SHA="$TAG" -t "nexo:$TAG" .
```

La imagen lleva su versión: el build arg `GIT_SHA` (default `dev`) queda como label OCI `org.opencontainers.image.revision` y como `NEXO_VERSION`, que el servidor imprime al arrancar (`nexo <versión> listening on http://0.0.0.0:8080`) y devuelve `nexo version`. El cuerpo de `/healthz` no cambia.

[`docker-compose.prod.yml`](docker-compose.prod.yml) levanta la app, PostgreSQL 17 (con healthcheck; la app espera a que la base esté sana; volumen con nombre `nexo_prod_pgdata`; la base no se publica en el host) y el servicio `backup` (ver [Backups y restore](#backups-y-restore)). El `docker-compose.yml` de desarrollo no cambia.

| Variable               | Default            | Descripción |
| ---------------------- | ------------------ | ----------- |
| `POSTGRES_PASSWORD`    | **obligatoria**    | Contraseña de PostgreSQL; compose arma con ella `DATABASE_URL`, así que tiene que ser segura para URL (por ejemplo `openssl rand -hex 32`). Sin ella compose no arranca. |
| `POSTGRES_USER`        | `nexo`             | Usuario de PostgreSQL. |
| `POSTGRES_DB`          | `nexo`             | Base de datos. |
| `NEXO_HTTP_BIND`       | `127.0.0.1`        | Dirección del host donde se publica la app (por defecto solo loopback: poné un reverse proxy con TLS adelante). |
| `NEXO_HTTP_PORT`       | `8080`             | Puerto del host. |
| `NEXO_COOKIE_SECURE`   | vacío → `true`     | Ver [Configuración](#configuración). Con `true`, el login solo funciona por HTTPS. |
| `NEXO_TRUSTED_PROXIES` | vacío → ninguno    | Ver [Configuración](#configuración). Si el proxy corre en el host y publica a `127.0.0.1:8080`, la app ve como peer el gateway de la red de compose (por ejemplo `172.18.0.1`): poné esa dirección exacta. |
| `NEXO_PUBLIC_URL`      | vacío              | Ver [Configuración](#configuración): la dirección pública del sitio. `nexo setup` imprime con ella el enlace completo y, si está puesta, solo se aceptan cambios enviados desde ella. |
| `NEXO_DB_POOL_SIZE`    | vacío → `8`        | Conexiones máximas del pool. |
| `NEXO_TAG`             | **obligatoria**    | Release a correr: el tag de la imagen (el SHA del commit con el que se construyó). Sin ella compose no arranca (`required variable NEXO_TAG is missing a value`). Nunca un tag flotante como `latest`. |
| `NEXO_IMAGE`           | `nexo`             | Repositorio de la imagen, sin el tag (por ejemplo `registry.example.com/nexo`); compose usa `${NEXO_IMAGE}:${NEXO_TAG}`. |
| `NEXO_BACKUP_DIR`      | `nexo_prod_backups` | Dónde quedan los backups: el volumen con nombre `nexo_prod_backups` o una ruta absoluta del host (por ejemplo `/srv/nexo/backups`). Ver [Backups y restore](#backups-y-restore). |
| `NEXO_BACKUP_INTERVAL` | `86400`            | Segundos entre backups periódicos (un día). |
| `NEXO_BACKUP_KEEP`     | `7`                | Backups de cada tipo que se conservan (periódicos y manuales por separado); los más viejos se borran después de cada backup exitoso. |

> **Antes de salir en vivo, configurá `NEXO_PUBLIC_URL` y `NEXO_TRUSTED_PROXIES`.** Detrás de un proxy que cambia el `Host` y no figura en `NEXO_TRUSTED_PROXIES`, nadie puede ingresar: Nexo cree que el pedido viene de otro sitio y responde 403. El log de la app lo dice, una vez por minuto como mucho, con el origen que llegó y el que esperaba (`request refused with HTTP 403: …`).

El `build:` del compose sirve para builds locales (`up --build`, que usa `NEXO_TAG` como `GIT_SHA`); para un release construí la imagen con `docker build` desde un checkout limpio de ese commit (ver [Release y rollback](#release-y-rollback)).

```bash
export POSTGRES_PASSWORD="$(openssl rand -hex 32)"   # guardala en tu gestor de secretos
export NEXO_TAG="$(git rev-parse --short HEAD)"      # la imagen nexo:$NEXO_TAG construida arriba
docker compose -f docker-compose.prod.yml up -d
docker compose -f docker-compose.prod.yml ps      # app y db "healthy"
curl -s http://127.0.0.1:8080/healthz              # "ok"
docker compose -f docker-compose.prod.yml logs app  # "demo seed skipped (NEXO_ENV=prod)"
```

### Puesta en marcha de una empresa

Una instalación es de una sola empresa. Con la base recién creada y la app corriendo (`healthy`), preparala una vez desde el servidor:

```bash
docker compose -f docker-compose.prod.yml exec app /app/nexo setup \
  --company "Acme SA" \
  --admin-first-name "Ana" --admin-last-name "Ruiz" --admin-email ana@acme.com \
  --time-zone America/Argentina/Buenos_Aires
```

`--time-zone` es opcional (por defecto, Buenos Aires); `nexo setup --help` explica cada opción. El comando le pone el nombre a la empresa que traen las migraciones y crea a la primera persona, con el rol Administrador y sin contraseña, todo o nada. Imprime **una única vez** el enlace para elegir la contraseña, que vale 7 días:

```text
Listo: «Acme SA» ya está en Nexo, con la zona horaria America/Argentina/Buenos_Aires.
Ana Ruiz (ana@acme.com) tiene el rol Administrador.

Enlace para elegir la contraseña:

https://nexo.example.com/invitacion/<64 caracteres>

Sirve una sola vez y vence el 21/12/2026 a las 12:00 (dura 7 días).
Nexo no lo guarda ni lo vuelve a mostrar: copialo ahora y pasáselo solo a esa persona.
```

Sin `NEXO_PUBLIC_URL` imprime solo la ruta (`/invitacion/…`): agregale adelante la dirección del sitio. Quien tenga ese enlace puede entrar como administrador, así que mandalo por un medio privado. Con `exec` queda solo en tu terminal; si usás `docker compose run`, agregá `--rm`, porque lo que imprime queda en los logs de ese contenedor mientras exista.

Si la instalación ya tiene personas o usuarios (también los demo), o si un dato no es válido, no cambia nada, dice por qué en stderr y termina con código 1 (0 si salió bien). Nunca carga los datos demo. Como el servidor al arrancar, aplica antes las migraciones pendientes.

Después, quien administra:

1. Abre el enlace, elige su contraseña y queda adentro del panel; de ahí pasa a la consola (`/admin`).
2. En Ajustes completa los datos generales (el email de soporte empieza vacío) y carga áreas, puestos y sedes.
3. Carga a las personas desde Usuarios.

Si el enlace venció o se perdió **antes de que ingrese**, dale uno nuevo; el anterior deja de funcionar:

```bash
docker compose -f docker-compose.prod.yml exec app /app/nexo setup --reissue --admin-email ana@acme.com
```

Una vez que ingresó, `--reissue` se niega: las contraseñas se restablecen desde la consola, por otra persona con el rol Administrador. Conviene que haya al menos dos.

### Healthcheck

`GET /healthz` responde `200` con el cuerpo `ok` solo si el servidor puede consultar PostgreSQL (`SELECT 1`, incluida la toma de una conexión del pool, con un límite de 2 s); si la base no responde, falla o tarda más, responde `503` con el cuerpo `unavailable`, sin detalles del error ni la URL de la base. Va fuera de las rutas de Leptos: no lee la sesión, no pasa por el rate-limit de login y lleva `Cache-Control: no-store`. Si exponés la app a internet, podés bloquear `/healthz` en el proxy: solo lo necesita el healthcheck.

No escribe en el log en cada llamada: el servidor deja una línea solo cuando el resultado cambia, `/healthz: unhealthy: <causa>` al pasar de sano a roto (la causa es el error de sqlx o el timeout, nunca la URL de la base) y `/healthz: healthy again` al recuperarse.

`/healthz` usa el mismo pool de conexiones que el tráfico (`NEXO_DB_POOL_SIZE`): si el pool está saturado y no se libera una conexión en 2 s, también responde `503`. Un `unhealthy` puede ser entonces sobrecarga y no una base caída; si el orquestador reinicia los contenedores `unhealthy`, un reinicio bajo carga corta las requests en curso. Revisá el log (`/healthz: unhealthy: … pool timed out …`) antes de subir el pool o los recursos.

La imagen no trae curl, así que el chequeo lo hace el propio binario: `nexo healthcheck` pide `/healthz` a la dirección en la que escucha el servidor (`LEPTOS_SITE_ADDR`; `0.0.0.0` se cambia por `127.0.0.1`) y termina con código 0 solo ante un `200` (con 1 y el motivo en stderr si no hay conexión, si el estado no es `200` o si no obtiene la respuesta dentro de 3 s en total, sumando conexión, envío y lectura). El `HEALTHCHECK` del `Dockerfile` y el de `docker-compose.prod.yml` lo corren cada 10 s (timeout 5 s, 3 reintentos, 30 s de gracia al arrancar para las migraciones): con la base caída la app pasa a `unhealthy` en unos 30 s, aunque el proceso siga vivo y el puerto abierto.

```bash
docker compose -f docker-compose.prod.yml exec app /app/nexo healthcheck && echo sano
```

### Backups y restore

El servicio `backup` del compose de producción (imagen oficial `postgres:17-alpine` con [`scripts/backup-loop.sh`](scripts/backup-loop.sh) montado de solo lectura; sin imágenes de terceros) hace un `pg_dump -Fc` de la base cada `NEXO_BACKUP_INTERVAL` segundos (por defecto, uno por día). Usa las mismas variables que la base (`POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`): la contraseña no va en ninguna imagen. Sus sesiones son de solo lectura (`default_transaction_read_only`), así que nunca escribe en la base de la app.

- **Dónde**: en `NEXO_BACKUP_DIR`, por defecto el volumen `nexo_prod_backups` (montado en `/backups` del contenedor). Archivos `nexo-auto-<UTC>.dump` (periódicos) y `nexo-manual-<UTC>[-<etiqueta>].dump` (de `scripts/backup.sh`), con permisos `600`. Cada dump se escribe en un archivo temporal oculto, se valida con `pg_restore --list` y recién entonces se renombra: un `*.dump` siempre está completo.
- **Cuándo**: el primero al arrancar el servicio (si no hay ninguno) y después cada intervalo contado desde el último periódico, así que reiniciar o redeployar no saltea ni duplica backups. Si un backup falla (por ejemplo, la base está caída) lo reintenta a los 5 minutos.
- **Retención**: después de cada backup exitoso se conservan los `NEXO_BACKUP_KEEP` (7) más nuevos de ese tipo y se borran los demás; los manuales se cuentan aparte, así que los diarios nunca desplazan al backup previo a un release. Si los backups fallan, no se borra nada.
- **Log**: una línea por backup, `nexo-backup: ok nexo-auto-….dump (<bytes> bytes, <s>s, db nexo@db); kept newest 7 auto, pruned 1` o `nexo-backup: FAILED …` con el error (`docker compose -f docker-compose.prod.yml logs backup`).
- **Salud**: el healthcheck del servicio (`nexo-backup check-fresh`, cada 5 minutos) lo marca `unhealthy` cuando el backup periódico más nuevo tiene más de 2 × `NEXO_BACKUP_INTERVAL` (dos días por defecto), es decir, cuando los backups dejaron de salir (base caída, disco lleno, contraseña cambiada), o cuando no hay ninguno y no se está escribiendo el primero pasados 5 minutos del arranque. Los manuales no cuentan. Vigilalo como el de `app`: `docker compose -f docker-compose.prod.yml ps backup` o `docker inspect --format '{{json .State.Health}}' <contenedor>` (la última línea dice la antigüedad del backup).
- **Al frenarlo** (`docker stop`, redeploy) termina en el acto: corta el dump en curso y borra su temporal. Al arrancar borra los temporales que hayan quedado de un corte brusco (`SIGKILL`, caída del host) de backups periódicos, sin importar su antigüedad (solo los escribe él). Los de backups manuales los borra al arrancar y antes de cada backup periódico, pero solo si tienen más de un día, para no pisar un `scripts/backup.sh` que esté corriendo en ese momento.

> **Un backup en el mismo host no es recuperación ante desastres**: si se pierde el disco o el servidor, se pierden la base y sus backups juntos. En producción activá las [copias fuera del servidor](#copias-fuera-del-servidor), que son automáticas y cifradas. Si copiás un backup a mano, son datos personales de RR.HH.: guardalo cifrado y con acceso restringido.

Todos los comandos necesitan el mismo entorno que cualquier comando de compose del stack (`POSTGRES_PASSWORD`, `NEXO_TAG`, …) y la base corriendo. `COMPOSE_PROJECT_NAME` cambia el proyecto y `NEXO_COMPOSE_FILE` el archivo de compose.

```bash
scripts/backup.sh before-$NEW                     # backup ahora; imprime el nombre (nexo-manual-<UTC>-before-<sha>.dump)
scripts/backup.sh --list                          # backups guardados, del más nuevo al más viejo, con su tamaño
scripts/backup.sh --fetch NOMBRE                  # copiarlo a ./NOMBRE, solo legible por vos (600)
scp NOMBRE backup-host:/ruta/                     # …y sacarlo del host
```

`--fetch NOMBRE [DESTINO]` valida el nombre (el de `--list`) antes de tocar Docker, escribe la copia en un temporal oculto con permisos `600` en el directorio de `DESTINO` y recién cuando el fetch terminó bien y trajo datos lo renombra sobre `DESTINO` (por defecto `./NOMBRE`; si es un directorio, `DESTINO/NOMBRE`). Así `DESTINO` siempre es una copia completa con `600`, aunque ya existiera con otros permisos; si algo falla, borra el temporal, deja intacto un `DESTINO` existente y sale con error. Con `DESTINO` `-` la escribe en stdout (los permisos de lo que reciba la salida son cosa tuya; a una terminal se niega). Sin `DESTINO` siempre escribe un archivo y nada en stdout, también con la salida a un pipe (`scripts/backup.sh --fetch NOMBRE | ...` recibe vacío y avisa en stderr); para pasarla por un pipe, usá `-`.

Con `NEXO_BACKUP_DIR` apuntando a una ruta del host, los archivos también se pueden copiar directo desde ahí (son de root, `600`).

**Restore** con [`scripts/restore.sh`](scripts/restore.sh). Reemplaza la base: **se pierde todo lo escrito después del backup**.

```bash
scripts/restore.sh NOMBRE            # muestra el plan (dump, base, servicios) y no hace nada
scripts/restore.sh --yes NOMBRE      # restaura
scripts/restore.sh --yes ./x.dump    # también acepta un archivo local (pg_dump -Fc)
```

Pasos: valida el dump (si no sirve, no toca nada); frena `app` y `backup`; restaura en una base nueva (`<db>_restore`, `pg_restore --single-transaction --exit-on-error --no-owner --no-privileges`) y la verifica (tiene tablas y `_sqlx_migrations`; muestra la última migración); la cambia por la actual, que **no se borra** sino que queda renombrada como `<db>_pre_restore_<UTC>`; levanta `app` (con la imagen `${NEXO_IMAGE}:${NEXO_TAG}` del entorno) y `backup`, y espera hasta que `app` esté `healthy` (`/healthz` = 200; hasta `NEXO_RESTORE_WAIT`, 180 s). Confirmado el restore, borrá la base anterior con el comando que imprime al final (`… exec db dropdb -U nexo nexo_pre_restore_<UTC>`): ocupa tanto espacio como la base.

Si algo sale mal:

- **Falla antes del cambio de bases**: la base queda intacta y vuelve a arrancar los mismos contenedores que frenó; sale con error.
- **Falla después del cambio** (ya confirmado; por ejemplo, se pierde el contenedor de restore al terminar): avisa que la base **sí** fue restaurada y que la anterior quedó como `<db>_pre_restore_<UTC>`, y sigue: levanta `app` (con el `NEXO_TAG` del entorno) y `backup` y espera `healthy`; solo sale con error si eso falla.
- **No puede saber si el cambio se hizo** (la consulta a la base falla): deja `app` y `backup` frenados e imprime cómo comprobarlo (`… exec db psql -U nexo -l`: si existe `<db>_pre_restore_<UTC>`, se restauró) y cómo levantarlos.
- **Se interrumpe** (Ctrl-C, `SIGTERM`, sesión SSH caída): frena y borra su contenedor de restore. Si el cambio todavía no se hizo, vuelve a arrancar lo que había frenado sobre la base intacta (puede quedar una `<db>_restore` a medias, que el próximo restore borra); si ya se hizo, no deshace nada y solo informa el estado y el comando para levantar lo que falte (`… up -d --no-deps app backup`).

#### Copias fuera del servidor

El servicio `offsite` del compose de producción cifra cada backup (los periódicos y los manuales) y lo sube a un bucket compatible con S3, de cualquier proveedor. Mira cada 5 minutos si hay backups nuevos, así que la copia sale pocos minutos después del backup. Está apagado por defecto: sin `COMPOSE_PROFILES=offsite` el servicio no existe, no se construye nada y los backups locales funcionan igual.

| Variable | Default | Descripción |
| --- | --- | --- |
| `COMPOSE_PROFILES` | vacío (apagado) | `offsite` prende las copias. Con las demás variables puestas pero sin esta, **no se copia nada**. |
| `NEXO_OFFSITE_ENDPOINT` | **obligatoria** | URL del servicio S3 del proveedor (`https://…`). |
| `NEXO_OFFSITE_BUCKET` | **obligatoria** | Bucket, privado. Tiene que existir: Nexo no lo crea. |
| `NEXO_OFFSITE_ACCESS_KEY_ID` | **obligatoria** | Id de la clave de acceso. Usá una solo para este bucket, con permiso de listar, leer, escribir y borrar. |
| `NEXO_OFFSITE_SECRET_ACCESS_KEY` | **obligatoria** | Secreto de esa clave. |
| `NEXO_OFFSITE_RECIPIENT` | **obligatoria** | Clave **pública** de cifrado (`age1…`). Si es otra cosa, el servicio no arranca. |
| `NEXO_OFFSITE_REGION` | `us-east-1` | Región, la que indique el proveedor. |
| `NEXO_OFFSITE_PREFIX` | `nexo` | Carpeta dentro del bucket. |
| `NEXO_OFFSITE_KEEP_DAILY` | `7` | Copias diarias que se conservan (y, aparte, cuántas manuales). |
| `NEXO_OFFSITE_KEEP_WEEKLY` | `4` | Copias semanales que se conservan. |

**1. El par de claves.** Se crea una sola vez, en tu computadora y **no en el servidor**, con [age](https://age-encryption.org) (`brew install age`, `apt install age`):

```bash
age-keygen -o nexo-backups.key      # imprime "Public key: age1…"
```

La pública (`age1…`) va en `NEXO_OFFSITE_RECIPIENT`. El archivo `nexo-backups.key` es la privada: guardalo en tu gestor de contraseñas y otra copia en un lugar distinto, nunca en el servidor, en el bucket ni en el repositorio. Con la pública solo se puede cifrar, así que quien entre al servidor o al bucket no puede leer las copias.

> **Si perdés la clave privada, perdés los backups del bucket**: nadie puede descifrarlos. Si cambiás de par, guardá la anterior mientras queden copias hechas con ella.

**2. Prenderlo.** Con las variables en el entorno del stack:

```bash
export COMPOSE_PROFILES=offsite      # más las NEXO_OFFSITE_*
docker compose -f docker-compose.prod.yml up -d offsite
docker compose -f docker-compose.prod.yml logs offsite     # "nexo-backup: ok off-host copy nexo-auto-….dump.age (…)"
scripts/backup.sh --offsite-list                           # lo que hay en el bucket, del más nuevo al más viejo
scripts/backup.sh --offsite-sync                           # subir ahora lo que falte, sin esperar (sale con 1 si algo falló)
```

Si al servicio le falta una variable o tiene una inválida (también una clave pública cortada o mal copiada), termina diciendo cuál en el log y `ps` lo muestra reiniciándose.

**Cómo ver si anda**: `docker compose -f docker-compose.prod.yml ps offsite`. Está `healthy` mientras en los últimos 30 minutos (seis pasadas) haya terminado bien una pasada o haya subido y verificado alguna copia: la primera vez, o al ponerse al día después de un corte, una pasada larga que avanza está sana. Pasa a `unhealthy` si no hubo ninguna de las dos cosas: clave revocada, bucket lleno, proveedor caído o una sola subida que tarda más que eso. Si no hubo ninguna desde que arrancó, lo marca a los 12 minutos. El motivo está en las líneas `FAILED` del log. Vigilalo como a `app` y `backup`: todavía nadie te avisa.

**Qué hace en cada pasada:**

- **Cifrar y subir**: cifra el dump a un archivo temporal con `age`, lo sube con `rclone` con un nombre provisorio (`<nombre>.dump.age.<azar>.part`) y lo compara con lo que mandó (tamaño y, si el proveedor lo da, checksum). Recién entonces lo copia, dentro del bucket, a `<nombre>.dump.age`, salvo que ya exista, y borra el provisorio. Así, todo lo que tiene nombre definitivo está completo y verificado.
- **Si falla**: deja `nexo-backup: FAILED …` en el log y reintenta a los 5 minutos. El backup local no se toca y los siguientes salen igual: es otro contenedor, que lee los backups en solo lectura y no tiene la contraseña de la base.
- **Dos pasadas a la vez** (el servicio y un `--offsite-sync`): la segunda espera a la primera. Aunque se pisaran, ninguna borra ni reemplaza una copia definitiva por una falla propia.
- **Retención**: conserva la copia más nueva de cada uno de los últimos 7 días y de cada una de las últimas 4 semanas (de lunes a domingo) que tengan alguna, y aparte las 7 manuales más nuevas. En cada pasada borra las demás, solo si no quedó nada sin subir, y nunca la más nueva. No toca archivos del bucket que no sean suyos.
- **Provisorios**: cada subida borra el suyo, también si falló. Los que igual hayan quedado se borran al día siguiente, antes de subir nada, para que no llenen el bucket. Si uno de una subida fallida no se puede borrar, ese backup no se vuelve a subir hasta que se pueda, para no sumar otro en cada intento.

**Proteger el bucket.** La clave de acceso del servidor puede borrar y reemplazar copias, y el servicio necesita esos permisos (sube, lee para verificar y borra las viejas): con una clave de solo escritura no funciona. Para que quien entre al servidor no pueda destruir los backups:

- Activá en el bucket el versionado o el bloqueo de objetos, y no le des a esa clave permiso para borrar versiones ni para cambiar la configuración del bucket. Así, lo borrado o reemplazado se puede recuperar.
- Con versionado, poné una regla del proveedor que elimine las versiones viejas pasado un tiempo (por ejemplo, 60 días): Nexo no las borra. Si el proveedor lo permite, sumá otra que descarte las subidas en partes que quedaron incompletas.
- Para restaurar alcanza con otra clave de solo lectura.

**Restaurar desde el bucket.** Hacen falta el repositorio, Docker, las variables del stack (con las `NEXO_OFFSITE_*`, salvo la clave pública) y el archivo de la clave privada. En un servidor nuevo, levantá **solo la base**: con el stack entero, la base vacía empezaría a subirse como si fuera un backup.

```bash
docker compose -f docker-compose.prod.yml up -d --wait db        # solo si el servidor es nuevo
scripts/backup.sh --offsite-list                                 # elegir la copia
scripts/backup.sh --offsite-fetch NOMBRE.dump.age ./nexo-backups.key   # la baja, descifra y valida en ./NOMBRE.dump (600)
scripts/restore.sh ./NOMBRE.dump                                 # muestra el plan
scripts/restore.sh --yes ./NOMBRE.dump                           # restaura (ver arriba) y levanta app y backup
docker compose -f docker-compose.prod.yml up -d                  # el resto, con offsite
rm ./NOMBRE.dump ./nexo-backups.key                              # el dump está sin cifrar, y la clave no se queda en el servidor
```

La clave entra al contenedor por stdin: no queda en un argumento, un log ni un archivo suyo. Con otra clave, o si la copia está cortada o alterada, `--offsite-fetch` falla y no escribe nada.

> **Que descifre prueba que la copia está entera, no quién la hizo ni que sea la que dice su nombre.** Quien pueda escribir en el bucket puede poner una copia vieja con un nombre más nuevo, y si además tiene la clave pública puede cifrar un dump propio. Por eso `--offsite-fetch` muestra cuándo se creó el dump (`Archive created at …`) y la hora de su nombre (`Name says …`), las dos en UTC, y avisa con `warning: this dump was not made when its name says` si difieren en más de 5 minutos. Miralas antes de restaurar; si no coinciden, no restaures hasta saber por qué. Esa fecha tampoco es una firma: un dump armado a propósito puede traer la que quiera.

Sin Nexo a mano también se puede: bajá el archivo desde el panel del proveedor y descifralo con `age -d -i nexo-backups.key -o NOMBRE.dump NOMBRE.dump.age`.

**Simulacro.** `bash scripts/drill-offsite.sh` prueba el circuito entero en contenedores descartables: una base con datos, backup, copia cifrada a un S3 local, varias pasadas a la vez, destrucción del stack con sus volúmenes, descarga, descifrado, restore y comparación de las filas y el checksum de cada tabla. Tarda cerca de un minuto y borra todo lo que crea (si lo matan a mitad de camino, lo borra la corrida siguiente). No usa tu bucket ni tu clave: después de configurar los reales, y cada tanto, bajá una copia con `--offsite-fetch` y tu clave privada desde tu computadora.

### Release y rollback

Cada release es una imagen `nexo:<sha>` (SHA corto o completo del commit) que **no se pisa ni se borra**: conservá al menos los tags de los últimos releases (no corras `docker image prune -a` en el host ni borres tags del registry), porque el rollback es volver a uno de ellos.

> **Las migraciones solo van hacia adelante.** El servidor aplica las migraciones nuevas al arrancar y no hay migraciones de bajada. Si un release aplicó una migración, el binario anterior no arranca contra esa base (sqlx encuentra una migración aplicada que no conoce y el arranque falla), así que volver al tag anterior exige **restaurar el backup previo al release** (ver [Backups y restore](#backups-y-restore)). Restaurar descarta lo escrito después del backup.

Orden: **backup → deploy → verificar `/healthz` → (si falla) rollback = tag anterior (+ restore si el release aplicó una migración)**.

Compose interpola el archivo entero en cualquier comando (también `ps`, `logs` o `exec`), así que `POSTGRES_PASSWORD` y `NEXO_TAG` tienen que estar en el entorno siempre; en los pasos de abajo `NEXO_TAG` es el release que corre en ese momento.

1. Construir la imagen desde un checkout limpio del commit a publicar:

   ```bash
   NEW="$(git rev-parse --short HEAD)"
   docker build --build-arg GIT_SHA="$NEW" -t "nexo:$NEW" .
   docker image inspect --format '{{ index .Config.Labels "org.opencontainers.image.revision" }}' "nexo:$NEW"   # = $NEW
   ```

2. Anotar el release en producción (`PREV`) y ver si el nuevo trae migraciones:

   ```bash
   PREV="$NEXO_TAG"                                                       # el release que corre hoy
   docker compose -f docker-compose.prod.yml exec app /app/nexo version   # "nexo $PREV"
   git diff --stat "$PREV" "$NEW" -- migrations/                          # vacío = sin migraciones nuevas
   ```

3. Backup de la base **antes** de deployar, y una copia fuera del host:

   ```bash
   DUMP="$(scripts/backup.sh "before-$NEW")"            # nexo-manual-<UTC>-before-<NEW>.dump
   scripts/backup.sh --offsite-sync                      # con las copias al bucket prendidas, alcanza con esto; si no:
   scripts/backup.sh --fetch "$DUMP"                     # copia local ./$DUMP (600); llevala a otro host
   ```

4. Deploy: cambiar solo `NEXO_TAG`.

   ```bash
   export NEXO_TAG="$NEW"
   docker compose -f docker-compose.prod.yml up -d app
   ```

5. Verificar: `app` pasa a `healthy`, `/healthz` responde `ok` y la versión es la nueva.

   ```bash
   docker compose -f docker-compose.prod.yml ps app                        # healthy
   curl -s http://127.0.0.1:8080/healthz                                  # ok
   docker compose -f docker-compose.prod.yml logs app | grep listening    # "nexo <NEW> listening on …"
   ```

6. Rollback, si la verificación falla:
   - **Sin migraciones nuevas** (paso 2 vacío): `export NEXO_TAG="$PREV"`, `docker compose -f docker-compose.prod.yml up -d app` y verificar como en el paso 5 (la versión vuelve a ser `PREV`).
   - **Con migraciones nuevas**: `export NEXO_TAG="$PREV"` y `scripts/restore.sh --yes "$DUMP"` (el backup del paso 3): frena la app nueva, restaura la base previa al release y levanta `PREV` esperando a que esté `healthy`. Verificar como en el paso 5. Se pierde lo escrito desde el backup.

En producción no hay usuarios demo: la base arranca solo con la organización demo vacía de la migración 0010, que `nexo setup` convierte en la de la empresa (ver [Puesta en marcha de una empresa](#puesta-en-marcha-de-una-empresa)). El deploy real (dokploy u otro) queda **fuera de este repositorio** y requiere autorización aparte; no publiques la imagen ni la expongas sin TLS y sin revisar la configuración anterior.

## Sistema de UI

Los tokens de diseño viven en [`style/tailwind.css`](style/tailwind.css), en un bloque `@theme static` de Tailwind v4: cada token genera utilidades (`bg-canvas`, `text-ink-muted`, `rounded-card`, `w-sidebar`, …) y además queda siempre como variable CSS en `:root` (`var(--color-brand-600)`). Usá los tokens en lugar de clases sueltas de la paleta (`bg-blue-600`, `slate-*`). La propuesta completa está en `research/humand/README.md` §3.

| Grupo | Tokens (`--color-*` salvo indicación) | Ejemplo de utilidad |
| --- | --- | --- |
| Superficies | `canvas` (fondo de la app), `surface` (tarjetas, top bar), `surface-muted` (cabecera de tabla, bloques de formulario) | `bg-surface` |
| Bordes | `line`, `line-strong` | `border-line` |
| Texto | `ink` (primario), `ink-muted` (secundario), `ink-subtle` (placeholders) | `text-ink-muted` |
| Marca (azul Nexo) | `brand-50`, `brand-100` (fondos suaves, píldora activa), `brand-600` (acción primaria), `brand-700` (hover), `on-brand` (texto sobre la marca) | `bg-brand-600 hover:bg-brand-700 text-on-brand` |
| Estados | `success`, `warning`, `danger`, `info`, `neutral`, `done`, cada uno con `-subtle` (fondo suave) y `-fg` (texto sobre el fondo suave) | `bg-success-subtle text-success-fg` |
| Sidebar colaborador (clara) | `sidebar-collab`, `sidebar-collab-active`, `sidebar-collab-ink`, `sidebar-collab-ink-active` | `bg-sidebar-collab` |
| Sidebar admin (oscura) | `sidebar-admin`, `sidebar-admin-active`, `sidebar-admin-ink`, `sidebar-admin-ink-muted` | `bg-sidebar-admin` |
| Radios (`--radius-*`) | `card` (16 px), `control` (8 px), `pill` | `rounded-card` |
| Sombras (`--shadow-*`) | `card` (mínima), `overlay` (menús, drawers) | `shadow-card` |
| Layout (`--spacing-*`, `--container-*`) | `topbar` (72 px), `sidebar` (280 px), `rail` (72 px), `panel` (352 px), `aside` (400 px), `drawer` (600 px); `container-content` (1000 px) | `h-topbar`, `w-sidebar`, `max-w-content` |

- **Tipografía**: Inter 4.1 (variable, normal e itálica) autoalojada en [`public/fonts/`](public/fonts/) con su licencia OFL (`Inter-LICENSE.txt`); se sirve en `/fonts/…` sin pedidos a terceros y es la fuente `sans` por defecto (`--font-sans`), con `font-display: swap` y la pila del sistema como respaldo. Origen: release oficial `https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip`, archivos sin modificar.
- **Base**: `body` usa `bg-canvas` y `text-ink`; cada página puede seguir pintando su propio fondo.
- **White-label**: los tokens no son `inline`, así que las utilidades leen la variable en tiempo de ejecución. Para cambiar la marca de una organización, redefiní `--color-brand-*` en `:root` (los alias que dependen de la marca, como `sidebar-collab-active`, se resuelven en `:root`, así que redefinirlos más abajo en el árbol no los cambia).

## Tests

```bash
docker compose up -d db
DATABASE_URL=postgres://nexo:nexo@localhost:5433/nexo cargo test --features ssr
```

Los tests de integración (`#[sqlx::test]`) crean bases aisladas por test.

Los scripts de backup y restore tienen sus propios chequeos, sin Docker ni PostgreSQL (`pg_dump`, `docker` y compañía son stubs): `bash scripts/test-backup.sh` (sale con 0 si pasan todos). El circuito real de las copias fuera del servidor lo prueba `bash scripts/drill-offsite.sh`, que necesita Docker (ver [Copias fuera del servidor](#copias-fuera-del-servidor)).

### CI

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) corre en cada push y pull request: `cargo test --features ssr` contra un PostgreSQL 17 como service container, y un chequeo de compilación del cliente WASM (`cargo check --lib --no-default-features --features hydrate --target wasm32-unknown-unknown`). Un job de lint aplica `cargo fmt --all -- --check`, `cargo clippy --features ssr --all-targets -- -D warnings` y `cargo clippy --lib --no-default-features --features hydrate --target wasm32-unknown-unknown -- -D warnings`. El toolchain sale de `rust-toolchain.toml`. Otro job, aparte y con su propio límite de 10 minutos, corre los chequeos de los scripts de backup y el simulacro de restauración desde el bucket.

## Usuarios demo (seed automático la primera vez, solo en `NEXO_ENV=dev`)

| Rol         | Email             | Contraseña   |
| ----------- | ----------------- | ------------ |
| Admin RRHH  | hr@nexo.dev       | nexo-demo123 |
| Líder       | lider@nexo.dev    | nexo-demo123 |
| Colaborador | colabora@nexo.dev | nexo-demo123 |

> Entorno de demo: usá tu propio seed y contraseñas fuertes antes de exponer cualquier instancia.

## Estructura

- `src/app.rs` — rutas y shell (Leptos)
- `src/auth.rs` — autenticación, sesiones y guard (`WithAuth`)
- `src/layout.rs` — chrome del panel (sidebar + topbar, móvil primero)
- `src/landing.rs` — landing pública (marketing, mobile-first)
- `src/comms.rs` — comunicación interna (muro + noticias + reacciones + comentarios)
- `src/culture.rs` — cultura (reconocimientos + canjes + celebraciones)
- `src/employees.rs` — legajo digital (CRUD admin + vista propia)
- `src/orgchart.rs` — organigrama (árbol con scoping por área)
- `src/leaves.rs` — vacaciones y permisos (saldos + aprobaciones)
- `src/attendance.rs` — asistencia (fichaje web) + turnos semanales
- `src/config.rs` — configuración por entorno (variables validadas al arrancar, proxies de confianza)
- `src/router.rs` — ensamblado del router de Axum (compartido con los tests HTTP)
- `src/health.rs` — `GET /healthz` (ping a PostgreSQL) y la sonda de `nexo healthcheck`
- `src/tenant.rs` — base multi-tenant (`organizations`; id fijo de la organización demo)
- `src/setup.rs` — `nexo setup`: la empresa y su primer administrador en una base de producción
- `src/seed.rs` — seed idempotente (transaccional, serializado entre arranques concurrentes, solo en dev) de usuarios y datos dentro de la organización demo
- `migrations/` — SQL de PostgreSQL (SQLx), 0001–0010 (0010: `organizations` + `tenant_id` en cada tabla de datos)
- `odd/tasks/hr-nucleo-mvp.md` — documento de feature (ODD): specs S1–S8 y logbook completo
