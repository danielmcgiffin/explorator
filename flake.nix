{
  description = "Explorator — lead radar for Quaestor";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      devShells = forAllSystems (system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };
          rustToolchain = pkgs.rust-bin.stable.latest.default.override {
            extensions = [ "rust-src" "rust-analyzer" ];
          };
        in
        {
          default = pkgs.mkShell {
            buildInputs = with pkgs; [
              # Rust
              rustToolchain
              pkg-config
              openssl

              # Node / SvelteKit
              nodejs_22
              nodePackages.npm

              # Dev tools
              sqlx-cli
              supabase-cli
              postgresql
              just
            ];

            env = {
              RUST_LOG = "info";
              RUST_BACKTRACE = "1";
            };

            shellHook = ''
              # Load latest AI tools
              export NPM_CONFIG_PREFIX="$PWD/.direnv/node_packages"
              export PATH="$NPM_CONFIG_PREFIX/bin:$PATH"
              
              # Ensure the directory exists
              mkdir -p "$NPM_CONFIG_PREFIX"

              # Use a lock file to prevent concurrent installs and only update once a day
              LAST_UPDATE_FILE="$NPM_CONFIG_PREFIX/.last_update"
              CURRENT_TIME=$(date +%s)
              UPDATE_INTERVAL=86400 # 24 hours

              if [ ! -f "$LAST_UPDATE_FILE" ] || [ $((CURRENT_TIME - $(cat "$LAST_UPDATE_FILE"))) -gt $UPDATE_INTERVAL ]; then
                (
                  # Simple lock mechanism
                  if mkdir "$NPM_CONFIG_PREFIX/install.lock" 2>/dev/null; then
                    npm install -g @openai/codex@latest @anthropic-ai/claude-code@latest @google/gemini-cli@latest --prefix "$NPM_CONFIG_PREFIX" --silent --no-audit --no-fund > /dev/null 2>&1
                    echo "$CURRENT_TIME" > "$LAST_UPDATE_FILE"
                    rmdir "$NPM_CONFIG_PREFIX/install.lock"
                  fi
                ) &
              fi
            '';
          };
        });
    };
}
