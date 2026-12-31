# A small Linux computer with SSH, a screen and the Tailscale app, for the tests to add.
FROM tailscale/tailscale:v1.104.7
RUN apk add --no-cache openssh-server openssh-sftp-server tigervnc xterm font-dejavu \
    && ssh-keygen -A \
    && adduser -D -s /bin/sh maya
COPY start.sh /start.sh
ENTRYPOINT ["/start.sh"]
