# Lumen avatar provenance

Lumen is a recolored adaptation of Victoria Rubin, pixiv Inc.'s β VRoid Studio AvatarSample_4. Victoria supplies the original 3D mesh, rig, expression morphs, clothing meshes and spring-bone data. ReflexCore gives the character silver-blue hair, a graphite-violet textile palette, nickel highlights and two thigh variants. The attached product reference supplied the quality target. No assets from it were used.

Pixiv's model-specific page identifies Victoria Rubin and dedicates the model to CC0 1.0. The VRM itself specifies CC0, use by everyone and commercial use allowed. The original source SHA-256 is `b1372131bdbf233f46320146d565f342a7e4f6f4b8f2aefb301f1a283ec07e1e`. [Pixiv model terms](https://vroid.pixiv.help/hc/ja/articles/360014900233) · [English terms](https://vroid.pixiv.help/hc/en-us/articles/360014900233) · [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) · [Pinned source mirror](https://github.com/madjin/vrm-samples/blob/e16eb187100149a315ad92c3c9968f1d5baa6c7d/vroid/beta/Victoria_Rubin.vrm).

The adaptation keeps the original meshes, UVs, skeleton, normal textures, blend shapes and hair spring data. The embedded material textures have a 1024-pixel maximum edge. The two avatar files differ chiefly in how the body texture covers the thighs and legs. Both preserve the same rig and outfit geometry. The pose and rendering support depend on the importing runtime.

| File | Bytes | SHA-256 |
|---|---:|---|
| Lumen-stockings.vrm | 7,950,372 | `c4d9f59ca5feb038711132a2bb7940ab208c0425171171ddf5e14b977e25b291` |
| Lumen-bare-legs.vrm | 7,911,836 | `4c0d3a3f869b5b7c554a1ca133fe7bc34361246bb8bb7700e099517d038e82e4` |

Build both files with Python 3, NumPy and Pillow. Use `python examples/build_companion_avatar.py --download --output export` to acquire the pinned input and write the two VRMs. The builder checks the source SHA-256 before processing. The dependencies are needed only to author or rebuild assets.

## Windows package inputs

Maintainers can check a prepared input directory without compiling the app or writing a package. From the repository root in Windows PowerShell, use the directory containing the six binaries and the directory containing the two Godot notices. They may be the same directory.

```powershell
.\tasks\Test-ReleaseInputs.ps1 -InputDirectory $inputs -NoticeDirectory $notices
```

The [input list](../tools/ReflexCore-ReleaseInputs.ps1) pins lengths and SHA-256 digests for eight files. The [builder](../packaging/Build-WindowsRelease.ps1) checks the supplied files before compilation. It checks all eight in staging immediately before packaging. If local notices are omitted during a build, the builder fetches them from the pinned Godot tag and checks them in staging. Offline inspection requires both local notices.

| Package file | Origin and review scope |
|---|---|
| `runtime/Godot.exe` | [Godot 4.7.2 stable](https://godotengine.org/download/archive/4.7.2-stable/), Windows x64, product version `4.7.2.stable.official`. |
| `runtime/LICENSE-GODOT.txt` and `runtime/THIRD-PARTY.txt` | Keep the [engine license](https://godotengine.org/license/) and [third-party notices](https://github.com/godotengine/godot/blob/4.7.2-stable/COPYRIGHT.txt) with this build. |
| `avatar.vrm` and `avatar-bare-legs.vrm` | Lumen stockings and bare legs. Their bytes match the two named exports above. Both live under `data/companion3d`. |
| `avatar-zxc.vrm` and `avatar-zxc-stockings.vrm` | ZXC standard and stockings. The [authoring record](REFLEXCOMPANION.md) describes the Lumen and Lunar geometry and separately supplied artwork. The hashes identify these specific exported files. |
| `Prerequisites/net48.exe` | Microsoft .NET Framework 4.8 [offline redistributable](https://learn.microsoft.com/en-us/dotnet/framework/deployment/deployment-guide-for-developers#redistributable-packages), product version `4.8.04115.00`. Packaging also checks the Microsoft signature. |

**Source trail.** The published authoring scripts trace the rig through [Midnight](../examples/build_companion_midnight.py), [Atelier](../examples/build_companion_atelier.py), [Refined](../examples/build_companion_refined.py), [Nocturne](../examples/build_companion_nocturne.py) and [Lunar](../examples/build_companion_lunar.py). All four packaged exports share the same 54 humanoid bone names and assignments. Their transforms differ. The [ZXC builder](../examples/build_companion_zxc.py) copies the template metadata before assigning a new title and thumbnail reference. This explains why the remaining fields match, including the CC0 label, even after the builder imports separate artwork.

**Distribution review.** The Victoria Rubin dedication covers the original model. It does not establish rights to separate illustrations or the Lunar contribution. The public record does not yet include a complete grant for those ZXC inputs. Confirm their origin and permitted distribution with the rights holder before the next release. Keep private authoring files out of the repository. Neither a matching digest nor a previous publication resolves this question.

**Windows checks.** The six binary inputs matched the retained Preview 5 input inventory. Seven packaged application files matched a current local installation. The .NET installer was checked separately. Missing, truncated and same-length substitutions failed the input checks. These tests did not create an installer or qualify a clean-machine upgrade.
