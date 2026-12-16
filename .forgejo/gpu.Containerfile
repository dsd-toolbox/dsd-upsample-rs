# ci-gpu: the gate image plus the Vulkan loader, the Mesa drivers (RADV for AMD, ANV for Intel, lavapipe as the
# software fallback) and vulkaninfo, for the GPU lanes of issue 185. NVIDIA's Vulkan driver comes from the host
# through the container toolkit, not from this image (its libGLX_nvidia.so.0 needs libXext and libX11, installed here). Runs the same Rust toolchains as ci-gate.
# Build gate.Containerfile first (a plain build gives the gate image), then on the runner host:
#   podman build -t ci-gpu:1 -f .forgejo/gpu.Containerfile .forgejo
# BASE names the gate image to extend (default saturn.home.arpa:30160/lab/ci-gate@sha256:7091f8af73ead6a8cdfb3ae96f736603cead9462c10870eee2942d1e3dd5eb81).
ARG BASE=saturn.home.arpa:30160/lab/ci-gate@sha256:7091f8af73ead6a8cdfb3ae96f736603cead9462c10870eee2942d1e3dd5eb81
FROM ${BASE}
USER 0
RUN dnf -y install --setopt=install_weak_deps=False \
      mesa-vulkan-drivers vulkan-loader vulkan-tools libXext libX11 \
 && dnf clean all && rm -rf /var/cache/dnf
USER 1001
