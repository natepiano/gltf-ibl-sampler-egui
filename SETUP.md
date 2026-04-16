# glTF IBL Sampler Setup Guide

This guide explains how to set up and run the glTF IBL Sampler tool on a Mac.

## Installation Steps

### 1. Install Vulkan SDK

1. Visit the Vulkan SDK download page: https://vulkan.lunarg.com/sdk/home
2. Select your operating system and download the latest version for MacOS
3. Run the downloaded package installer

### 2. Set Environment Variables

After installing the Vulkan SDK, add it to your path by modifying your shell configuration file:

#### For macOS/Linux (zsh)

Add the following to your `~/.zshrc`:

```sh
# Setup MoltenVK and Vulkan SDK environment variables
# This configures paths for Vulkan development on macOS using MoltenVK (Metal-based Vulkan implementation)
source ~/VulkanSDK/1.4.309.0/setup-env.sh &>/dev/null || echo "MoltenVK setup script not found
```
(make sure the path matches your installation)

Then apply the changes:

```sh
source ~/.zshrc
```

### 3. Clone and Run the Repository

1. Fork the repository on GitHub if you want to make and save your own changes
2. Clone your fork (or the original repository):

```sh
git clone https://github.com/yourusername/gltf-ibl-sampler-egui.git
cd gltf-ibl-sampler-egui
```

3. Build and run the project:

```sh
cargo run --release
```

## Troubleshooting

- If you encounter errors about missing Vulkan components, ensure your environment variables are set correctly
- Verify the Vulkan SDK is installed properly by running `vulkaninfo` in your terminal
- For macOS users: Make sure you have run `source ~/.zshrc` or started a new terminal session after updating environment variables

## Notes

- The application requires a system with Vulkan support (either native or through MoltenVK on macOS)
- Performance will be best on systems with dedicated GPUs
