#!/bin/sh
# The shared test Dovecot every Inbox agent walks on (round 13): one container on exos named
# inbox-dovecot-shared, reachable on the tailnet only (never public): IMAPS 100.76.251.88:39993,
# submission with implicit TLS :39465 and with STARTTLS :39587. Any user name logs in with the
# password r12-dovecot-test (a fresh name is a fresh mailbox, with Drafts, Sent, Trash and Junk).
# Mail taken by submission is delivered here (scripts/dovecot-shared/relay.py, a sidecar named
# inbox-dovecot-shared-relay): a recipient's mailbox is its address's local part.
# Its certificate is signed by the test CA in $INBOX_TEST_CERTS (default
# ~/.config/inbox-dev/test-certs, made here when missing): pass ca.pem as --test-ca.
#
#   scripts/dovecot-shared.sh             start it, or say it is up (safe to run twice)
#   scripts/dovecot-shared.sh reset USER  empty USER's mailboxes (its folders stay)
#   scripts/dovecot-shared.sh status
#
# Never remove it at the end of a round: other agents use it. Experiments of your own go in a
# container of your own name on other ports.
set -eu
HOST=${INBOX_DOVECOT_HOST:-exos}
ADDR=100.76.251.88
NAME=inbox-dovecot-shared
VOLUME=inbox-dovecot-mail
PASSWORD=r12-dovecot-test
CERTS=${INBOX_TEST_CERTS:-$HOME/.config/inbox-dev/test-certs}
HERE=$(cd "$(dirname "$0")" && pwd)/dovecot-shared

certs() {
    [ -s "$CERTS/ca.pem" ] && [ -s "$CERTS/srv.pem" ] && [ -s "$CERTS/srv.key" ] && return 0
    mkdir -p "$CERTS"
    (
        cd "$CERTS"
        openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=Inbox test CA" -keyout ca.key -out ca.pem 2>/dev/null
        openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout srv.key -out srv.csr 2>/dev/null
        printf 'subjectAltName=DNS:localhost,DNS:exos,IP:127.0.0.1,IP:%s\n' "$ADDR" > san.ext
        openssl x509 -req -in srv.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 3650 -extfile san.ext -out srv.pem 2>/dev/null
        rm -f srv.csr san.ext ca.srl
    )
}
relay() {
    ssh "$HOST" "docker ps --format '{{.Names}}' | grep -qx $NAME-relay" && return 0
    ssh "$HOST" "docker rm -f $NAME-relay >/dev/null 2>&1; docker run -d --name $NAME-relay --restart unless-stopped \
        --network container:$NAME -v \$HOME/$NAME/relay.py:/relay.py:ro python:3.13-alpine python -u /relay.py >/dev/null"
}
up() {
    relay
    echo "$NAME is up: IMAPS $ADDR:39993, submission $ADDR:39465 (TLS) and :39587 (STARTTLS)"
}

case "${1:-start}" in
start)
    if ssh "$HOST" "docker ps --format '{{.Names}}' | grep -qx $NAME"; then
        up
        exit 0
    fi
    if ssh "$HOST" "docker ps -a --format '{{.Names}}' | grep -qx $NAME"; then
        ssh "$HOST" "docker start $NAME >/dev/null"
    else
        certs
        ssh "$HOST" "mkdir -p ~/$NAME/ssl && chmod 755 ~/$NAME ~/$NAME/ssl"
        scp -q "$CERTS/srv.pem" "$HOST:$NAME/ssl/tls.crt"
        scp -q "$CERTS/srv.key" "$HOST:$NAME/ssl/tls.key"
        scp -q "$HERE/relay.conf" "$HERE/relay.py" "$HOST:$NAME/"
        ssh "$HOST" "chmod 644 ~/$NAME/ssl/* ~/$NAME/relay.* && docker run -d --name $NAME --restart unless-stopped \
            -e USER_PASSWORD=$PASSWORD -v $VOLUME:/srv/vmail -v \$HOME/$NAME/ssl:/etc/dovecot/ssl:ro \
            -v \$HOME/$NAME/relay.conf:/etc/dovecot/conf.d/zz-relay.conf:ro \
            -p $ADDR:39993:31993 -p $ADDR:39465:31465 -p $ADDR:39587:31587 \
            dovecot/dovecot:latest >/dev/null"
    fi
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        if ssh "$HOST" "docker logs $NAME 2>&1 | grep -q 'starting up'"; then
            up
            exit 0
        fi
        sleep 1
    done
    echo "$NAME didn't start; see: ssh $HOST docker logs $NAME" >&2
    exit 1
    ;;
reset)
    user=${2:?usage: dovecot-shared.sh reset USER}
    case "$user" in *[!A-Za-z0-9._@+-]*) echo "a test user name, please" >&2; exit 2 ;; esac
    ssh "$HOST" "docker exec $NAME doveadm expunge -u '$user' mailbox '*' all"
    echo "emptied $user's mailboxes"
    ;;
status)
    ssh "$HOST" "docker ps -a --filter name=^/$NAME\$ --format '{{.Names}} {{.Status}} {{.Ports}}'"
    ;;
*)
    echo "usage: dovecot-shared.sh [start|reset USER|status]" >&2
    exit 2
    ;;
esac
