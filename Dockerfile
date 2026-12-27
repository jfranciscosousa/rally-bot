# Builder and runtime use the same Debian release, so that glibc matches.
FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS builder
ARG BLOOD_VERSION=0.0.25
ARG BLOOD_SHA256=0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates clang-16 curl git libc6-dev \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL -o /tmp/blood.tar.gz \
        "https://github.com/anomalyco/blood/releases/download/v${BLOOD_VERSION}/blood-${BLOOD_VERSION}-linux-x86_64.tar.gz" \
    && echo "${BLOOD_SHA256}  /tmp/blood.tar.gz" | sha256sum -c - \
    && mkdir /opt/blood \
    && tar -xzf /tmp/blood.tar.gz -C /opt/blood \
    && rm /tmp/blood.tar.gz
ENV PATH=/opt/blood:$PATH BLOOD_CC=clang-16 BLOOD_TOOLCHAIN=local
WORKDIR /app
# The dependencies are fetched again only when the manifest or the lock changes.
COPY package.blood package.lock ./
RUN blood pkg fetch
COPY src src
RUN BLOOD_CPU=generic blood build rally.main --release --frozen -o /out/bot

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/*
# Makes glibc return freed memory to the system.
ENV MALLOC_TRIM_THRESHOLD_=131072
COPY --from=builder /out/bot /bot
USER 10001:10001
EXPOSE 8080
HEALTHCHECK --start-period=30s CMD ["/bot", "healthcheck"]
ENTRYPOINT ["/bot"]
