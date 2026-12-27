# Pictures for the Versions page

Put your own 3D renders in this folder. Each one replaces the stand-in picture behind the cards of
that update the next time the launcher is built.

Every picture is the same size: **1200 x 1600 pixels, 3:4 upright, JPG** (PNG works too). Aim for
under 500 KB each. The launcher crops nothing if the shape is right, and scales the picture down to
fit the card.

The version number and the update's name are written over the bottom quarter, on a dark fade, so keep
the subject in the upper three quarters.

| File | Update | Cards that use it |
| --- | --- | --- |
| `1.8.jpg` | Bountiful Update | 1.8.9 |
| `1.9.jpg` | Combat Update | 1.9 to 1.9.4 |
| `1.10.jpg` | Frostburn Update | 1.10 to 1.10.2 |
| `1.11.jpg` | Exploration Update | 1.11 to 1.11.2 |
| `1.12.jpg` | World of Color Update | 1.12 to 1.12.2 |
| `1.13.jpg` | Update Aquatic | 1.13 to 1.13.2 |
| `1.14.jpg` | Village & Pillage | 1.14 to 1.14.4 |
| `1.15.jpg` | Buzzy Bees | 1.15 to 1.15.2 |
| `1.16.jpg` | Nether Update | 1.16 to 1.16.5 |
| `1.17.jpg` | Caves & Cliffs: Part I | 1.17 and 1.17.1 |
| `1.18.jpg` | Caves & Cliffs: Part II | 1.18 to 1.18.2 |
| `1.19.jpg` | The Wild Update | 1.19 to 1.19.4 |
| `1.20.jpg` | Trails & Tales | 1.20 to 1.20.2 |
| `1.20.3.jpg` | Bats and Pots | 1.20.3 and 1.20.4 |
| `1.20.5.jpg` | Armored Paws | 1.20.5 and 1.20.6 |
| `1.21.jpg` | Tricky Trials | 1.21 and 1.21.1 |
| `1.21.2.jpg` | Bundles of Bravery | 1.21.2 and 1.21.3 |
| `1.21.4.jpg` | The Garden Awakens | 1.21.4 |
| `1.21.5.jpg` | Spring to Life | 1.21.5 |
| `1.21.6.jpg` | Chase the Skies | 1.21.6 to 1.21.8 |
| `1.21.9.jpg` | The Copper Age | 1.21.9 and 1.21.10 |
| `1.21.11.jpg` | Mounts of Mayhem | 1.21.11 |
| `26.1.jpg` | Tiny Takeover | 26.1 to 26.1.2 |
| `26.2.jpg` | Chaos Cubed | 26.2 |
| `26.3.jpg` | Wilderness Bound | 26.3 |
| `26.4.jpg` | Deep Freeze | 26.4 and 26.4.1 |

To give one version a picture of its own, name the file after exactly that version. `1.21.10.jpg`
is used for 1.21.10 only, and 1.21.9 keeps `1.21.9.jpg`.

A version newer than this list gets its card straight away with a general stand-in. Name a file
after it, such as `26.5.jpg`, to give it a picture, and add its update to
`src/version_library.rs` to give it a name.

## What may go here

Use renders you made yourself. Mojang's
[usage guidelines](https://www.minecraft.net/en-us/usage-guidelines) don't permit their update
artwork, logos or textures in a launcher that is shared with other people, paid or free.

The pictures in `placeholders/` are original scenes made for Snowball Client by
`tools/version_art.py` in Blender. They contain no Minecraft textures, models or artwork.
