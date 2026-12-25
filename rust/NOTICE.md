# Notices

The Rust samples are free software under GPL-3.0-or-later. The full text is in
`LICENSE.txt` beside the title, and in the PS5_Vulkan repository. The original
samples in the rest of this repository stay under the MIT License.

| Part | License | Source |
| --- | --- | --- |
| Rust samples | GPL-3.0-or-later | https://github.com/renan-marcel/PS5_VulkanTemplate |
| Original samples and shaders | MIT, Sascha Willems and Mihawk | https://github.com/mihawk-99/PS5_VulkanTemplate |
| `ps5-vulkan`, title startup and native tool | GPL-3.0-or-later | https://github.com/renan-marcel/PS5_Vulkan |
| RADV and the Mesa runtime | MIT, and the licenses listed by Mesa | https://github.com/mihawk-99/PS5_Mesa |
| PS5 Payload SDK and its platform layer | GPL-3.0-or-later, and the licenses listed there | https://github.com/renan-marcel/PS5_PayloadSDK |
| `ash` | MIT or Apache-2.0 | https://github.com/ash-rs/ash |
| `glam`, `serde`, `serde_json` | MIT or Apache-2.0 | https://crates.io |
| `zune-png` and its parts | MIT, Apache-2.0 or Zlib | https://github.com/etemesi254/zune-image |
| Lantern model | CC0-1.0, Microsoft (sbtron) | https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/Lantern |
| Flight Helmet model | CC0-1.0, Microsoft | https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/FlightHelmet |
| Knight model | CC-BY-3.0, piacenti (OpenGameArt), converted by Sascha Willems | https://opengameart.org/content/knight-2 |
| Retro UFO models | CC-BY-3.0, Sascha Willems | https://github.com/SaschaWillems/Vulkan-Assets |
| Cobblestone textures | CC0-1.0, Rob Tuytel (Poly Haven), converted to KTX | https://polyhaven.com/a/cobblestone_floor_01 |
| Interface kit (`crates/kit`), its sounds and its music | GPL-3.0-or-later, BlackBearReloaded | https://github.com/blackbearreloaded/ps5-homebrew-ui |
| Shadow scenes, floor, sky cube and stars | MIT, Mihawk | https://github.com/mihawk-99/PS5_VulkanTemplate |
| Texture patterns in blocks | GPL-3.0-or-later, made by `tools/textures.py` with ISPC Texture Compressor (MIT, Intel) and imagecodecs (BSD-3-Clause, Christoph Gohlke), which are not shipped | https://github.com/GameTechDev/ISPCTextureCompressor |

`assets/NOTICES.txt` lists the models, textures, fonts and sounds by file.

## Source of version 1.5.0

The title's own source is this repository at the tag `rust-v1.5.0`. It links:

| Part | Revision |
| --- | --- |
| [PS5_Vulkan](https://github.com/renan-marcel/PS5_Vulkan), startup, link recipe and `libc.prx` | `cb669a2b682895bac7cf967c71ea1f2ca52da416` |
| [PS5_Vulkan](https://github.com/renan-marcel/PS5_Vulkan), the `ps5-vulkan` crate | `675639157d5baffec6535c0076365dad257dd6f0` |
| [PS5_Mesa](https://github.com/renan-marcel/PS5_Mesa), RADV without assertions | `1ba9874f478657ccf6da72ce55f0260164cc0bd0` |
| [PS5_PayloadSDK](https://github.com/renan-marcel/PS5_PayloadSDK), v1.7.1 | `6283b8bdb73b3c3ba10a923955ea14b83b93235e` |

`Cargo.lock` pins the Rust crates, and `README.md` has the build commands.
