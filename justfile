default:
    just --list

build:
    cargo build --release

install:
    cargo install --path .

deploy:
    #!/usr/bin/env bash
    brew list flyctl &>/dev/null || brew install flyctl
    fly deploy

logs:
    #!/usr/bin/env bash
    brew list flyctl &>/dev/null || brew install flyctl
    fly logs -a silo-piotrek

# Cloudflare tunnel for remote access
tunnel:
    #!/usr/bin/env bash
    set -e
    TUNNEL_NAME="silo"
    HOSTNAME="silo.piotrek.app"
    LOCAL_PORT="3033"

    # Check if authenticated
    if ! cloudflared tunnel list &>/dev/null; then
        echo "Not authenticated. Running cloudflared tunnel login..."
        cloudflared tunnel login
    fi

    # Check if tunnel exists, create if not
    if ! cloudflared tunnel list | grep -q "$TUNNEL_NAME"; then
        echo "Creating tunnel $TUNNEL_NAME..."
        cloudflared tunnel create "$TUNNEL_NAME"
    fi

    # Get tunnel ID
    TUNNEL_ID=$(cloudflared tunnel list | grep "$TUNNEL_NAME" | awk '{print $1}')

    # Create DNS route (will fail silently if already exists)
    cloudflared tunnel route dns "$TUNNEL_NAME" "$HOSTNAME" 2>/dev/null || true

    # Create temp config
    CONFIG=$(mktemp)
    cat > "$CONFIG" <<EOF
    tunnel: $TUNNEL_ID
    credentials-file: $HOME/.cloudflared/$TUNNEL_ID.json

    ingress:
      - hostname: $HOSTNAME
        service: http://localhost:$LOCAL_PORT
      - service: http_status:404
    EOF

    cleanup() {
        rm -f "$CONFIG"
        echo -e "\nTunnel closed."
    }
    trap cleanup EXIT INT TERM

    echo "Starting tunnel: https://$HOSTNAME -> localhost:$LOCAL_PORT"
    cloudflared tunnel --config "$CONFIG" run "$TUNNEL_NAME"
