# Piloto — T5: backups cifrados fuera del servidor

Nota de T5 (S2) de `odd/tasks/piloto.md`, sobre `be5b209` (29/12). El padre la incorpora a ese documento.

## Qué se hizo

- Servicio `offsite` en `docker-compose.prod.yml`: cifra cada backup local (periódico o manual) con `age` y lo sube con `rclone` a un bucket compatible con S3. Mira cada 5 minutos; lo que falla se reintenta en la pasada siguiente.
- `scripts/backup-loop.sh` suma `offsite-loop`, `offsite-sync`, `offsite-list` y `offsite-fetch`. `scripts/backup.sh` suma `--offsite-list`, `--offsite-sync` y `--offsite-fetch NOMBRE ARCHIVO_DE_CLAVE [DESTINO]`, que deja un dump validado para `scripts/restore.sh`, que no cambió.
- `scripts/offsite.Dockerfile`: Alpine 3.23 oficial con los paquetes `age` y `rclone`.
- `scripts/drill-offsite.sh`: el simulacro completo, en contenedores descartables. Corre en CI en un job aparte (`backups`, límite de 10 minutos).
- README, «Copias fuera del servidor»: variables, claves, retención, restaurar desde el bucket y simulacro.

## Decisiones

- **Apagado por defecto**, con un perfil de compose (`COMPOSE_PROFILES=offsite`). Sin él, la configuración que resuelve compose es idéntica a la de `be5b209`. El costo: si se cargan las `NEXO_OFFSITE_*` y se olvida el perfil, no se copia nada ni avisa.
- **Otro contenedor**, para que una subida trabada no frene el backup local. Lee los backups en solo lectura y no tiene la contraseña de la base; el de backups no tiene las credenciales del bucket.
- **`age`**: cifra con la clave pública y detecta un archivo cortado o alterado. **`rclone`**: sirve para cualquier S3, reintenta y verifica; recibe las credenciales por entorno, nunca por argumentos. Los dos son libres y no piden cuenta.
- **Subida**: se cifra primero a un archivo, así un cifrado cortado no llega al bucket. Se confía en que S3 publica un objeto recién cuando su subida terminó. Después se compara tamaño y checksum, y la copia que no coincide se borra.
- **Sin archivo de estado**: lo que ya se subió se sabe listando el bucket.
- **Retención**: 7 diarias, 4 semanales y 7 manuales. Se borra solo después de subir bien, solo archivos propios y nunca el más nuevo de cada tipo.
- **S3 del simulacro**: Versity S3 Gateway v1.12.0 (Apache-2.0). Las imágenes oficiales de MinIO ya no se pueden bajar de Docker Hub ni de quay.io.

## Resultado observado

- `bash scripts/test-backup.sh`: antes de implementar, 83 pasan y 21 fallan; después, 104 y 0, en macOS y en Debian. `shellcheck scripts/*.sh`: sin observaciones.
- `bash scripts/drill-offsite.sh`: 11 pasan, 0 fallan, 45 s. Con 54 tablas y 2142 filas, después de destruir el stack y sus volúmenes, la base restaurada tiene las mismas filas y el mismo checksum en cada tabla. También probó: credencial incorrecta (sale con 1, el backup local queda), otra clave privada y copia cortada (rechazadas, sin dejar archivo), poda, y ningún secreto en los logs.
- El simulacro detecta el error que importa: con el cifrado sacado a propósito, falla en «the object is not an age file».
- A mano: un archivo de 300 MB, que se sube en partes, llegó bien (12 s); un destino que no responde queda en el log en 6 s.

Sin probar: un proveedor real, Dokploy, el job en GitHub Actions, y el restore del simulacro con la app real (usa un contenedor de relleno).

## Qué tiene que dar el usuario

1. Un bucket privado en un proveedor compatible con S3: endpoint, región y nombre. Conviene que tenga versionado o bloqueo de objetos, porque la credencial del servidor puede borrar copias.
2. Una clave de acceso solo para ese bucket (listar, leer, escribir y borrar).
3. El par de claves de `age`, creado en su computadora. En el servidor va solo la pública. **Si pierde la privada, pierde las copias.**

## Qué queda

- Avisar cuando las copias dejan de salir: hoy solo queda en el log.
- Con el bucket real, bajar y descifrar una copia con la clave privada verdadera antes de cargar datos del piloto.
