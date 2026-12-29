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
- **Subida**: se cifra primero a un archivo, así un cifrado cortado no llega al bucket. Se sube con un nombre provisorio, se compara (tamaño y checksum) y recién entonces se copia al nombre definitivo, dentro del bucket. Se confía en que S3 publica un objeto entero o no lo publica.
- **Sin archivo de estado**: lo que ya se subió se sabe listando el bucket.
- **Retención**: 7 diarias, 4 semanales y 7 manuales. Se poda en cada pasada, solo si no quedó nada sin subir, solo archivos propios y nunca el más nuevo de cada tipo.
- **S3 del simulacro**: Versity S3 Gateway v1.12.0 (Apache-2.0). Las imágenes oficiales de MinIO ya no se pueden bajar de Docker Hub ni de quay.io.

## Review de `043c509` y lo que se corrigió

`review-4451d93314f6ed26`, aprobado, 3 lentes, seis observaciones que no bloqueaban. Las seis están corregidas:

1. **Dos pasadas a la vez podían borrar una copia buena.** Ahora cada subida va a `<nombre>.dump.age.<azar>.part` y una pasada solo borra su propio provisorio; el definitivo no se reemplaza si ya existe. Además, el servicio y `--offsite-sync` comparten un lock (`flock`) sobre el directorio de backups, que sigue montado en solo lectura. El kernel lo suelta cuando termina quien lo tenía, así que no hay locks viejos que recuperar.
2. **Una copia sin verificar podía pasar por buena.** Con ese esquema, lo no verificado nunca tiene nombre definitivo. Los provisorios de más de un día se borran.
3. **Una poda que fallaba no se reintentaba.** Ahora se poda en cada pasada, y si falla, la pasada sale con 1.
4. **No se notaba si las copias dejaban de salir.** El servicio tiene healthcheck: `unhealthy` si la última pasada buena tiene más de 30 minutos (6 pasadas de 5), a los 12 minutos de arrancar si nunca hubo una, y con configuración inválida.
5. **Una clave pública mal copiada pasaba.** Se prueba cifrando algo vacío al arrancar; si no sirve, sale con 1 y un mensaje claro.
6. **Descifrar no prueba el origen.** El README lo explica, y `--offsite-fetch` muestra la fecha del dump y la de su nombre, y avisa si difieren en más de 5 minutos.

En una cosa el README se aparta de lo que pedía el review: no recomienda una clave de solo escritura, porque el servicio tiene que leer para verificar y borrar para podar. Recomienda versionado o bloqueo de objetos, con una clave que no pueda borrar versiones.

## Review de `afdd661` y lo que se corrigió

`review-31849b690eb69206`, aprobado, 2 lentes, dos observaciones. Las dos están corregidas:

1. **Una pasada larga que avanzaba se veía `unhealthy`.** La marca del healthcheck se renueva también con cada copia subida y verificada, no solo al terminar la pasada. Sin una cosa ni la otra en 30 minutos, sigue siendo `unhealthy`.
2. **Los `.part` viejos podían llenar el bucket y trabar todo.** Ahora se borran antes de subir. Además, al revisar «cada pasada borra su propio `.part`» aparecieron dos huecos, también cerrados:
   - Si `rclone` informaba un error pero el objeto había quedado guardado, no se intentaba borrar.
   - Si tampoco se podía borrar, cada reintento sumaba otro del tamaño del backup. Ahora queda uno por backup como máximo: no se vuelve a subir hasta borrar el anterior. Los backups más nuevos no esperan por eso. El registro vive en el contenedor, así que recrearlo permite uno más.

## Resultado observado

- `bash scripts/test-backup.sh`: antes de implementar, 83 pasan y 21 fallan; después, 104 y 0. Con los tests del review, 98 y 19 antes de corregir (dos de esas fallas eran esperas de 5 s vencidas por la carga de la máquina, y no se repitieron); después, 123 y 0, en macOS y en Debian. Con los del segundo review, 125 y 5 antes; después, 130 y 0. `shellcheck scripts/*.sh`: sin observaciones.
- `bash scripts/drill-offsite.sh`: 14 pasan, 0 fallan, cerca de 55 s. Con 54 tablas y 2142 filas, después de destruir el stack y sus volúmenes, la base restaurada tiene las mismas filas y el mismo checksum en cada tabla. También probó: credencial incorrecta (sale con 1, el backup local queda), otra clave privada y copia cortada (rechazadas, sin dejar archivo), poda, y ningún secreto en los logs. Desde el review, también: cuatro pasadas a la vez dejan una sola copia buena y ningún `.part`, y una copia puesta con otro nombre da el aviso.
- El simulacro falló una vez, por su propia red: con dos redes, un contenedor cada tanto no resolvía el nombre del S3 local. Ahora usa una sola, como producción. También daba por bueno cualquier rechazo; ahora exige el motivo correcto. Con eso, cinco corridas seguidas pasaron.
- Una corrida del simulacro matada con `SIGKILL` no llega a limpiar. Cada corrida borra primero lo que dejaron las anteriores cuyo proceso ya no existe, y nunca lo de una viva. Probado: una matada a mitad, y después dos a la vez.
- El simulacro detecta el error que importa: con el cifrado sacado a propósito, falla en «the object is not an age file».
- A mano: un archivo de 300 MB, que se sube en partes, llegó bien (12 s); un destino que no responde queda en el log en 6 s y Docker marca el servicio `unhealthy`.

Sin probar: un proveedor real, Dokploy, el job en GitHub Actions, y el restore del simulacro con la app real (usa un contenedor de relleno).

## Qué tiene que dar el usuario

1. Un bucket privado en un proveedor compatible con S3: endpoint, región y nombre. Conviene que tenga versionado o bloqueo de objetos, porque la credencial del servidor puede borrar copias.
2. Una clave de acceso solo para ese bucket (listar, leer, escribir y borrar).
3. El par de claves de `age`, creado en su computadora. En el servidor va solo la pública. **Si pierde la privada, pierde las copias.**

## Qué queda

- Avisar a alguien cuando las copias dejan de salir: hoy se ve en `docker compose ps` y en el log, pero hay que mirar.
- Con el bucket real, bajar y descifrar una copia con la clave privada verdadera antes de cargar datos del piloto.
