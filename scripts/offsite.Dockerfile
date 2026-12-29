# Image of the `offsite` service of docker-compose.prod.yml: official Alpine
# plus two packages of its signed repository, age (encryption with a public
# key) and rclone (S3 client). It holds no script, setting or secret: compose
# mounts scripts/backup-loop.sh and passes the settings.
FROM alpine:3.23
RUN apk add --no-cache age rclone ca-certificates
