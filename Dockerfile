# syntax=docker/dockerfile:1.29.0@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
#
# The Hybrid server image: one static (musl) binary on an empty base. /licenses/ holds the
# licences (LICENSE, NOTICE, THIRD-PARTY-LICENSES, THIRD-PARTY-IMAGE.txt).
#
#   docker build -t hybrid .                       builds the binary in the image
#   docker build --target proxy -t hybrid-proxy .  the proxy image (hybrid-proxy)
#   cargo xtask docker [--proxy] [--push]             builds the binaries on the host (faster,
#                                                     sccache) and uses BINARY=prebuilt
#
# The build stage runs on the build machine and cross-compiles for each target platform with
# cargo-zigbuild, so multi-arch builds (linux/amd64, linux/arm64) need no emulation.
#
# Plugins: a static binary cannot load libraries, so the image also has `hybrid-gnu` (the same
# commit linked against glibc 2.28) and the glibc files it and a Java runtime need. The static
# binary starts it in its place only when plugins/ holds plugins (crates/hybrid/src/runtime.rs);
# without plugins nothing of it runs.

ARG BINARY=build

# Base images by digest (Dependabot updates them, .github/dependabot.yml).
FROM --platform=$BUILDPLATFORM rust:1.99.0-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS tools
# The downloaded tools are checked against these SHA-256 sums (per build machine architecture);
# a new version needs its new sums.
ARG ZIG_VERSION=0.14.1
ARG ZIG_SHA256_X86_64=24aeeec8af16c381934a6cd7d95c807a8cb2cf7df9fa40d359aa884195c4716c
ARG ZIG_SHA256_AARCH64=f7a654acc967864f7a050ddacfaa778c7504a0eca8d2b678839c21eea47c992b
ARG ZIGBUILD_VERSION=0.24.1
ARG ZIGBUILD_SHA256_X86_64=32581c8e13f27a807bb244aaaac870522f5b51263c766cf77b1a99771ce9fa5c
ARG ZIGBUILD_SHA256_AARCH64=70bb4c9cc71a6d16211b9079996e3cd588671053312adeff4d043499ed887601
ARG CARGO_ABOUT_VERSION=0.9.3
ARG CARGO_ABOUT_SHA256_X86_64=3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4
ARG CARGO_ABOUT_SHA256_AARCH64=eb4d9ff6ebd2518152a8308729431a04b3836e71d2bd5ead7aea69f91a71162e
# make: the build of jemalloc (the allocator of the static x86-64 builds). Downloads are tried
# again on failure (a short outage or rate limit must not fail the image); the checksums stay.
RUN apt-get -o Acquire::Retries=5 update && apt-get -o Acquire::Retries=5 install -y --no-install-recommends curl xz-utils ca-certificates python3 make \
    && rm -rf /var/lib/apt/lists/* \
    && arch="$(uname -m)" \
    && case "${arch}" in \
      x86_64) about_sha="${CARGO_ABOUT_SHA256_X86_64}" zig_sha="${ZIG_SHA256_X86_64}" zigbuild_sha="${ZIGBUILD_SHA256_X86_64}" ;; \
      aarch64) about_sha="${CARGO_ABOUT_SHA256_AARCH64}" zig_sha="${ZIG_SHA256_AARCH64}" zigbuild_sha="${ZIGBUILD_SHA256_AARCH64}" ;; \
      *) echo "unsupported build architecture ${arch}" >&2; exit 1 ;; \
    esac \
    && about="cargo-about-${CARGO_ABOUT_VERSION}-${arch}-unknown-linux-musl" \
    && curl -fsSL --retry 8 --retry-all-errors -o /tmp/about.tar.gz "https://github.com/EmbarkStudios/cargo-about/releases/download/${CARGO_ABOUT_VERSION}/${about}.tar.gz" \
    && echo "${about_sha}  /tmp/about.tar.gz" | sha256sum -c - \
    && tar -xzf /tmp/about.tar.gz --strip-components=1 -C /usr/local/cargo/bin "${about}/cargo-about" \
    && curl -fsSL --retry 8 --retry-all-errors -o /tmp/zig.tar.xz "https://ziglang.org/download/${ZIG_VERSION}/zig-${arch}-linux-${ZIG_VERSION}.tar.xz" \
    && echo "${zig_sha}  /tmp/zig.tar.xz" | sha256sum -c - \
    && tar -xJf /tmp/zig.tar.xz -C /opt && ln -s /opt/zig-*/zig /usr/local/bin/zig \
    && zigbuild="cargo-zigbuild-${arch}-unknown-linux-gnu" \
    && curl -fsSL --retry 8 --retry-all-errors -o /tmp/zigbuild.tar.xz "https://github.com/rust-cross/cargo-zigbuild/releases/download/v${ZIGBUILD_VERSION}/${zigbuild}.tar.xz" \
    && echo "${zigbuild_sha}  /tmp/zigbuild.tar.xz" | sha256sum -c - \
    && tar -xJf /tmp/zigbuild.tar.xz --strip-components=1 -C /usr/local/cargo/bin "${zigbuild}/cargo-zigbuild" \
    && rm /tmp/about.tar.gz /tmp/zig.tar.xz /tmp/zigbuild.tar.xz \
    && rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
       x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu
# More tries for crate downloads (cargo waits longer each time and honours Retry-After).
ENV CARGO_NET_RETRY=10
WORKDIR /src
COPY . .
# The commit shown by `hybrid --version` (the build context has no .git).
ARG HYBRID_COMMIT=
ENV HYBRID_COMMIT=${HYBRID_COMMIT}

FROM tools AS build
ARG TARGETARCH
# The build extracts the Vanilla data from Mojang's server jars (and downloads a JDK for that)
# into ~/.cache/hybrid; the cache mount keeps both between builds.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/root/.cache/hybrid,id=hybrid-data,sharing=locked \
    --mount=type=cache,target=/src/target,id=hybrid-target-${TARGETARCH} \
    case "${TARGETARCH}" in \
      amd64) triple=x86_64-unknown-linux-musl gnu=x86_64-unknown-linux-gnu evex=-mevex512 ;; \
      arm64) triple=aarch64-unknown-linux-musl gnu=aarch64-unknown-linux-gnu evex= ;; \
      *) echo "unsupported architecture ${TARGETARCH}" >&2; exit 1 ;; \
    esac \
    # The third-party licences of both builds: into the image and embedded in the binaries.
    && mkdir -p /out/licenses \
    && python3 scripts/release/third-party-licenses.py --target "${triple}" --target "${gnu}" \
       --output /out/licenses/THIRD-PARTY-LICENSES \
    && export HYBRID_THIRD_PARTY_LICENSES=/out/licenses/THIRD-PARTY-LICENSES \
    # zig's clang turns off evex512 for the x86-64 baseline; libdeflate's AVX-512 code needs it.
    && CFLAGS_x86_64_unknown_linux_musl=-mevex512 cargo zigbuild --release --locked -p hybrid --target "${triple}" \
    && mkdir -p /out && cp "target/${triple}/release/hybrid" /out/hybrid \
    # Only for the x86-64 target: for arm64 the variable reaches the host's gcc (build scripts).
    && CFLAGS_x86_64_unknown_linux_gnu="${evex}" cargo zigbuild --release --locked -p hybrid --features release-allocator --target "${gnu}.2.28" \
    && cp "target/${gnu}/release/hybrid" /out/hybrid-gnu \
    # amd64: also the x86-64-v3 build (AVX2), which the baseline binary starts where the CPU has it.
    && if [ "${TARGETARCH}" = amd64 ]; then \
         RUSTFLAGS="-C target-cpu=x86-64-v3" CFLAGS_x86_64_unknown_linux_musl=-mevex512 \
           cargo zigbuild --release --locked -p hybrid --target "${triple}" --target-dir target/v3 \
         && cp "target/v3/${triple}/release/hybrid" /out/hybrid-x86-64-v3; \
       fi

# The proxy: one static binary of its own, with its third-party licences.
FROM tools AS proxy-build
ARG TARGETARCH
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/root/.cache/hybrid,id=hybrid-data,sharing=locked \
    --mount=type=cache,target=/src/target,id=hybrid-target-${TARGETARCH} \
    case "${TARGETARCH}" in \
      amd64) triple=x86_64-unknown-linux-musl ;; \
      arm64) triple=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported architecture ${TARGETARCH}" >&2; exit 1 ;; \
    esac \
    && mkdir -p /out-proxy/licenses \
    && python3 scripts/release/third-party-licenses.py --crate hybrid-proxy --target "${triple}" \
       --output /out-proxy/licenses/THIRD-PARTY-LICENSES \
    && CFLAGS_x86_64_unknown_linux_musl=-mevex512 cargo zigbuild --release --locked -p hybrid-proxy --target "${triple}" \
    && cp "target/${triple}/release/hybrid-proxy" /out-proxy/hybrid-proxy

FROM scratch AS binary-build
COPY --from=build /out/ /

FROM scratch AS binary-prebuilt
ARG TARGETARCH
COPY target/docker/${TARGETARCH}/ /

FROM binary-${BINARY} AS binary

# The data folder, owned by the server user (an empty base has no mkdir), and the applets of a
# static busybox for the entrypoint (Pterodactyl's STARTUP command). The busybox binary comes
# from the target platform's image by COPY, so multi-arch builds need no emulation.
FROM --platform=$BUILDPLATFORM busybox:stable-musl@sha256:3c6ae8008e2c2eedd141725c30b20d9c36b026eb796688f88205845ef17aa213 AS data
RUN mkdir -p /rootfs/data /rootfs/tmp /rootfs/bin && chown 10001:10001 /rootfs/data \
    && chmod 1777 /rootfs/tmp \
    && for applet in sh sed env; do ln -s busybox "/rootfs/bin/${applet}"; done

FROM busybox:stable-musl@sha256:3c6ae8008e2c2eedd141725c30b20d9c36b026eb796688f88205845ef17aa213 AS busybox

# The glibc files hybrid-gnu and the Open Bukkit Layer's Java runtime load, from Debian of the
# target platform. Only copied, nothing runs, so no emulation.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS debian
FROM scratch AS glibc-amd64
COPY --from=debian /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2 /lib64/
COPY --from=debian /usr/lib/x86_64-linux-gnu/libc.so.6 /usr/lib/x86_64-linux-gnu/libm.so.6 \
     /usr/lib/x86_64-linux-gnu/libdl.so.2 /usr/lib/x86_64-linux-gnu/libpthread.so.0 \
     /usr/lib/x86_64-linux-gnu/librt.so.1 /usr/lib/x86_64-linux-gnu/libgcc_s.so.1 \
     /lib/x86_64-linux-gnu/
FROM scratch AS glibc-arm64
COPY --from=debian /usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1 /lib/
COPY --from=debian /usr/lib/aarch64-linux-gnu/libc.so.6 /usr/lib/aarch64-linux-gnu/libm.so.6 \
     /usr/lib/aarch64-linux-gnu/libdl.so.2 /usr/lib/aarch64-linux-gnu/libpthread.so.0 \
     /usr/lib/aarch64-linux-gnu/librt.so.1 /usr/lib/aarch64-linux-gnu/libgcc_s.so.1 \
     /lib/aarch64-linux-gnu/
FROM glibc-${TARGETARCH} AS glibc

# The licences: Hybrid's, the third-party ones of the binaries (from the binary stage) and
# those of the image's other programs, with Debian's copyright files of the glibc packages.
FROM scratch AS licenses
COPY LICENSE NOTICE scripts/docker/THIRD-PARTY-IMAGE.txt /licenses/
COPY --from=debian /usr/share/doc/libc6/copyright /licenses/debian/libc6/
COPY --from=debian /usr/share/doc/libgcc-s1/copyright /licenses/debian/libgcc-s1/
COPY --from=debian /usr/share/common-licenses/GPL-2 /usr/share/common-licenses/GPL-3 \
     /usr/share/common-licenses/LGPL-2.1 /licenses/debian/common-licenses/

# The proxy image (--target proxy): the static proxy binary, its licences and an empty /data,
# nothing else (no shell). Prebuilt binaries come from target/docker-proxy/<arch>/.
FROM scratch AS proxy-binary-build
COPY --from=proxy-build /out-proxy/ /

FROM scratch AS proxy-binary-prebuilt
ARG TARGETARCH
COPY target/docker-proxy/${TARGETARCH}/ /

FROM proxy-binary-${BINARY} AS proxy-binary

FROM --platform=$BUILDPLATFORM busybox:stable-musl@sha256:3c6ae8008e2c2eedd141725c30b20d9c36b026eb796688f88205845ef17aa213 AS proxy-data
RUN mkdir -p /rootfs/data /rootfs/tmp && chown 10001:10001 /rootfs/data && chmod 1777 /rootfs/tmp

FROM scratch AS proxy
COPY --from=proxy-data /rootfs/ /
COPY --from=proxy-binary / /
COPY LICENSE NOTICE /licenses/
COPY scripts/docker/THIRD-PARTY-IMAGE-PROXY.txt /licenses/THIRD-PARTY-IMAGE.txt
USER 10001:10001
WORKDIR /data
VOLUME /data
EXPOSE 25577/tcp
# /data holds proxy.toml (written with defaults on the first start) and forwarding.secret
# (created with a random secret if missing). HYBRID_PROXY_SECRET sets the forwarding secret
# instead of the file; HYBRID_LOG the log level. Console commands on standard input
# (docker run -it, docker attach).
ENV HYBRID_LOG=info
# SIGTERM disconnects the players cleanly and exits.
STOPSIGNAL SIGTERM
ENTRYPOINT ["/hybrid-proxy"]
CMD ["--dir", "/data"]

FROM scratch
COPY --from=data /rootfs/ /
COPY --from=busybox /bin/busybox /bin/busybox
COPY --from=glibc / /
COPY --from=binary / /
COPY --from=licenses / /
COPY --chmod=755 scripts/docker/entrypoint.sh /entrypoint.sh
USER 10001:10001
WORKDIR /data
VOLUME /data
EXPOSE 25565/tcp
# Every key of hybrid.toml and server.properties can be set as HYBRID_<KEY>, e.g.
# HYBRID_SERVER_PORT, HYBRID_MOTD, HYBRID_PERFORMANCE__TICK__PARALLEL_DIMENSIONS.
# HYBRID_EULA=true accepts the Minecraft EULA. An empty variable is ignored.
# The default profile is balanced; HYBRID_PROFILE=vanilla gives the most exact Vanilla behaviour.
# Pterodactyl: the egg deploy/pterodactyl/egg-hybrid.json (STARTUP, /home/container).
ENV HYBRID_LOG=info
# The first start downloads the Vanilla jar and generates the spawn area.
HEALTHCHECK --interval=30s --timeout=10s --start-period=5m --retries=3 \
    CMD ["/hybrid", "health", "--dir", "/data"]
# SIGTERM saves all worlds and players, then exits; give it time (docker stop -t 60).
STOPSIGNAL SIGTERM
ENTRYPOINT ["/entrypoint.sh"]
CMD ["run", "--dir", "/data"]
