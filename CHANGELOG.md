# Changelog

## [1.3.0](https://github.com/beyondhumane/arca/compare/v1.2.0...v1.3.0) (2026-12-26)


### Features

* **arca-gui:** reveal passwords in place and retry the last one ([f41b463](https://github.com/beyondhumane/arca/commit/f41b463459bb6784f18e29ac746d03700bb75e50))


### Bug fixes

* **arca-gui:** keep files opened from same-named archives apart ([046eee8](https://github.com/beyondhumane/arca/commit/046eee8f41c8f92b09c44c3d2de6a3fcd4fd1212))

## [1.2.0](https://github.com/beyondhumane/arca/compare/v1.1.0...v1.2.0) (2026-12-13)


### Features

* **arca-gui:** draw tab icons like the list and drop the accent line ([6290355](https://github.com/beyondhumane/arca/commit/6290355207e40fda4ece45977fe313417d3c6c00))
* **arca-gui:** rework the settings title, language picker and shortcuts ([54ff53a](https://github.com/beyondhumane/arca/commit/54ff53a8accd874d5f75436b283feeb5fcfb6a43))
* **arca-setup:** choose which formats Arca opens ([fe0ad3c](https://github.com/beyondhumane/arca/commit/fe0ad3ce094b067159b107062f1eee2ac41d3a1f))
* **arca-setup:** slide the option switches ([ce2c2cc](https://github.com/beyondhumane/arca/commit/ce2c2cc183477f15d66c8cef8a83fa61855ed55d))
* **arca-setup:** tick disc images by default ([cd3776c](https://github.com/beyondhumane/arca/commit/cd3776c979670385ba362ebdbc78cbd820919fac))
* **installer:** ship Arca's own installer in releases ([a616e89](https://github.com/beyondhumane/arca/commit/a616e899aa01f334acee2350940b8c94c5b3ef5e))


### Bug fixes

* **arca-gui:** clamp a stale list cursor before Shift+arrow selection ([3b22a53](https://github.com/beyondhumane/arca/commit/3b22a533480ee94b838b38313d92908d89a8ca90))
* **arca-gui:** let the tabs close up smoothly when a middle tab is closed ([3e8f71a](https://github.com/beyondhumane/arca/commit/3e8f71a3c9e4928e1c1dc7fa77b7a2d84790cd6f))
* **arca-gui:** never lose files when moving folders on disk ([1d4c575](https://github.com/beyondhumane/arca/commit/1d4c5757ba98b6b86856a472d8b19cd0439e382c))
* **arca-gui:** only take cut entries out of an archive that landed whole ([acf3256](https://github.com/beyondhumane/arca/commit/acf3256020dcedf252f098482467c811b6ae2b93))
* **arca-gui:** stop a $ before a non-ASCII letter crashing the preview ([c3206cd](https://github.com/beyondhumane/arca/commit/c3206cdd0d240f8a398e0b55def61a2e05343e9f))
* extract a split or multivolume archive once when every part is picked ([c2be518](https://github.com/beyondhumane/arca/commit/c2be518b4f96ad5b6175f3f707787de504e4b589))


### Documentation

* **arca-gui:** say what the release page constant is for ([c37d1bf](https://github.com/beyondhumane/arca/commit/c37d1bf2e02b41fab6a438a195e6852b5c45c636))

## [1.1.0](https://github.com/beyondhumane/arca/compare/v1.0.0...v1.1.0) (2026-12-07)


### Features

* **arca-gui:** animate tabs as they are added and dragged ([7bc5d3b](https://github.com/beyondhumane/arca/commit/7bc5d3bf3b4f5f040c2d030426c6739360d11359))
* **arca-gui:** let shortcuts be changed in Settings ([d59485a](https://github.com/beyondhumane/arca/commit/d59485abd6e31c579f6797e418bc77f6d6832501))
* **arca-gui:** open a folder or archive in a new window ([c41c29b](https://github.com/beyondhumane/arca/commit/c41c29baa8a9dc4e36990a13627250388b16268a))
* **arca-gui:** open a folder or archive in a new window ([54013b4](https://github.com/beyondhumane/arca/commit/54013b4abfabbfffda31c5556e90307c2bfb004e))
* **arca-gui:** open several places in tabs ([9c5cd30](https://github.com/beyondhumane/arca/commit/9c5cd30f886111ba3cf92b030ed28c6c50ff93be))
* **arca-gui:** put navigation on the path bar and always show the tabs ([347fcac](https://github.com/beyondhumane/arca/commit/347fcacd7f10d83aa580466434c5854224040a22))
* **arca-gui:** put the window buttons on the row of tabs ([0c2c00e](https://github.com/beyondhumane/arca/commit/0c2c00e24e25796e9a0f7c7f42bdc83f727ab0aa))
* **arca-gui:** show the system's file icons, with Arca's as an option ([a65be95](https://github.com/beyondhumane/arca/commit/a65be9577b607ebbee5cd6997e37aea56fcc3383))
* **arca-icons:** look up file icons on macOS and Linux, at two sizes ([571a9f1](https://github.com/beyondhumane/arca/commit/571a9f18960c2cfc22874089dbdcd417dce58c64))


### Bug fixes

* **arca-7z:** keep level-1 Deflate from growing incompressible data ([d71a980](https://github.com/beyondhumane/arca/commit/d71a980020c9948a0adc344d4dea3a99ec3d3d78))
* **arca-gui:** browse a folder passed on the command line ([848dcb4](https://github.com/beyondhumane/arca/commit/848dcb4f24161d08abde3a4bca9547cfedf8a745))
* **arca-gui:** centre the footer in windows without the system frame ([16d205b](https://github.com/beyondhumane/arca/commit/16d205bf213d3c717588743d05c1cf45d2211512))
* **arca-gui:** drop a dragged tab where it is drawn ([ea96973](https://github.com/beyondhumane/arca/commit/ea969735cdd7d9e37cbd579c92f5714551dddca9))
* **arca-gui:** end names cut short in the list with an ellipsis ([eba3800](https://github.com/beyondhumane/arca/commit/eba380028256605439097319c2718d6d68e5fac9))
* **arca-gui:** keep Alt+D working from a text box ([17cc68a](https://github.com/beyondhumane/arca/commit/17cc68a33ec56cb594d771c29a18ba3c75c284b7))
* **arca-gui:** keep empty folders when adding a folder to an archive ([09077eb](https://github.com/beyondhumane/arca/commit/09077eb973f20c5d45486d35492cd4e0dd0ce9b0))
* **arca-gui:** keep text inside the space it is given ([1c5aa88](https://github.com/beyondhumane/arca/commit/1c5aa88c83e5f0442fb8f13c9a8def28563a373a)), closes [#119](https://github.com/beyondhumane/arca/issues/119) [#113](https://github.com/beyondhumane/arca/issues/113)
* **arca-gui:** keep the active tab and the new-tab button in view ([c02b79a](https://github.com/beyondhumane/arca/commit/c02b79a432299e7979ef745040f2279ecad51f7c))
* **arca-gui:** keep the list scrolling while a band or files are held ([0a463d4](https://github.com/beyondhumane/arca/commit/0a463d4dc84574d73e4ea9fa1262efcb59f74d54))
* **arca-gui:** lay out the Shift+F10 menu like the right-click one ([f0596ce](https://github.com/beyondhumane/arca/commit/f0596cee9ef0701edb086ba3bad3748cfdc7c11a))
* **arca-gui:** let menus taller than the window scroll inside it ([0ae3b53](https://github.com/beyondhumane/arca/commit/0ae3b53ccb2a3f522831d6e053e21f17ae5557b8))
* **arca-gui:** let quick double clicks go down folder after folder ([ab2d525](https://github.com/beyondhumane/arca/commit/ab2d52584f91806188ec5b2491d2d79aa794a0a7))
* **arca-gui:** refine Ukrainian sidebar strings ([fd8161a](https://github.com/beyondhumane/arca/commit/fd8161ad4c720d044b09f168f60fdefbd5c11074))
* **arca-gui:** rename the selected item with F2, not the one under the cursor ([43db264](https://github.com/beyondhumane/arca/commit/43db26489c0cc459bc85d905031fbb3f8c096fc1)), closes [#112](https://github.com/beyondhumane/arca/issues/112)
* **arca-gui:** show a menu whole when the window has room for it ([2110b6b](https://github.com/beyondhumane/arca/commit/2110b6b7e93e0990fc3cb0fa79515f6aefcab845))
* **arca-gui:** stop deselected rows glowing when scrolled back into view ([347b39e](https://github.com/beyondhumane/arca/commit/347b39e3babc57abf5b0a9a820cf469f641f1c33))
* **arca-shell:** show the Arca icon in the classic context menu ([d7f5f76](https://github.com/beyondhumane/arca/commit/d7f5f76e9874a3bfca5183296be170d193b8249a))
* **arca-zip:** keep level-1 deflate from growing incompressible data ([c313952](https://github.com/beyondhumane/arca/commit/c313952639ab8d944a729c24dc7e3504d83dc047)), closes [#114](https://github.com/beyondhumane/arca/issues/114)
* **installer:** never close the Explorer to replace the shell extension ([b925d47](https://github.com/beyondhumane/arca/commit/b925d47fabb95b97e58df17de4a08b7dededfcd3))
* keep empty directories when creating TAR and ZIP archives ([1919137](https://github.com/beyondhumane/arca/commit/1919137c5e5d63b22704d75756c0ef888dc6c614)), closes [#115](https://github.com/beyondhumane/arca/issues/115)
* **windows:** stop listing Arca twice under Show more options ([426fc56](https://github.com/beyondhumane/arca/commit/426fc5677b2a190f43f3982bdfe2863b4d1c86b3))


### Documentation

* add issue and pull request templates ([7b3ad3c](https://github.com/beyondhumane/arca/commit/7b3ad3c459c612cb3382b6f01fa9272b3fb8760f))
* add Spanish README and a language switcher to every guide page ([#122](https://github.com/beyondhumane/arca/issues/122)) ([511cb7c](https://github.com/beyondhumane/arca/commit/511cb7c31c4f942f3ea9139e97a908314e83da18))
* reconcile roadmap, TAR links and bzip2 notes with the code ([#125](https://github.com/beyondhumane/arca/issues/125)) ([ee46e49](https://github.com/beyondhumane/arca/commit/ee46e49ca77156be2cfb6f15fed562ddf92c5a6f))

## [1.0.0](https://github.com/beyondhumane/arca/compare/v0.10.0...v1.0.0) (2026-11-18)


### Features

* **arca-7z:** create a 7z into any seekable writer ([b195e9f](https://github.com/beyondhumane/arca/commit/b195e9f260f0284884d6e07bd68877341851e0d4))
* **arca-7z:** keep each block's method and filters when editing ([5a96a00](https://github.com/beyondhumane/arca/commit/5a96a0085306287d3671af1d26309f6be8e062ad))
* **arca-7z:** read PPMd blocks ([5ac7af1](https://github.com/beyondhumane/arca/commit/5ac7af1133573a521e3f8f1356792f69c0b1d9a3))
* **arca-7z:** rewrite archives with entries removed, renamed or added ([f29d1fe](https://github.com/beyondhumane/arca/commit/f29d1fe06048df542c79ce0bdb203f899a6cf4b4))
* **arca-7z:** salvage the intact blocks of a damaged 7z ([2f4c323](https://github.com/beyondhumane/arca/commit/2f4c32387bf48e01e0b22f5908cf2dbf8d3cbbfc))
* **arca-7z:** write LZMA, PPMd, BZip2 and Deflate with per-machine filters ([4669bfd](https://github.com/beyondhumane/arca/commit/4669bfdeca387776466899faa77bf10cdc7c1b8f))
* **arca-bench:** add a synthetic benchmark of every codec Arca writes ([5d17ebd](https://github.com/beyondhumane/arca/commit/5d17ebd179603a3fa79603a083773ae29d649f34))
* **arca-cli:** add arca bench --codecs ([1731296](https://github.com/beyondhumane/arca/commit/17312960e756ac548b976de4b2bb38f8d8f67de8))
* **arca-cli:** add diff command ([58962ad](https://github.com/beyondhumane/arca/commit/58962adc2296b55686229726963d1f1a3a35405b))
* **arca-cli:** add hash command ([66d856a](https://github.com/beyondhumane/arca/commit/66d856a686e724f1ab6a2912d8b18a58fab6a039))
* **arca-cli:** add repair command for damaged ZIP archives ([0f4dad0](https://github.com/beyondhumane/arca/commit/0f4dad0d470d1c35636ee1134ede2473b05ad586))
* **arca-cli:** add the comment command ([42ba2e1](https://github.com/beyondhumane/arca/commit/42ba2e1324685e2ed202dd6fb33a3245bdc11263))
* **arca-cli:** keep symbolic and hard links in TAR archives ([22c6704](https://github.com/beyondhumane/arca/commit/22c6704bcfe38387593002707e7413b6baedf871))
* **arca-cli:** make self-extracting programs with --sfx ([d7f3059](https://github.com/beyondhumane/arca/commit/d7f3059bea282b4808d51a1256cbd2f5de688e04))
* **arca-cli:** repair TAR, 7z and RAR archives as well as ZIP ([2fea48d](https://github.com/beyondhumane/arca/commit/2fea48dc83d3bcff629af2cb30045af5f91766a8))
* **arca-cli:** select LZMA, PPMd, BZip2 or Deflate for .7z ([8dd136c](https://github.com/beyondhumane/arca/commit/8dd136ca7bce5ec596c7ee63c48bfbcd87fa0d69))
* **arca-cli:** show ZIP comments when listing ([f38dc0f](https://github.com/beyondhumane/arca/commit/f38dc0fbb79aed97cc1c24c2fc66d5d9cb062f34))
* **arca-cli:** split new archives into volumes with -v ([e8fb54d](https://github.com/beyondhumane/arca/commit/e8fb54dddad3f85c5a9cd3d7719fa17e47632bdf))
* **arca-compare:** compare two archives or an archive and a folder ([ce6be58](https://github.com/beyondhumane/arca/commit/ce6be58aada9b92c0e8f1f6d76e84d630b8c8bd8))
* **arca-core:** add streaming checksum hasher ([19ccc4f](https://github.com/beyondhumane/arca/commit/19ccc4f11af59bf98804da2b1c44257c35c09b4c))
* **arca-core:** add the self-extractor trailer and payload window ([6a87cc9](https://github.com/beyondhumane/arca/commit/6a87cc990389f3120f684de40f2ae862a8109734))
* **arca-core:** keep a split archive's own parts out of its inputs ([b5a53d6](https://github.com/beyondhumane/arca/commit/b5a53d6d23c170c8053c8fefd0a6b8ab097c3998))
* **arca-core:** read and write archives split into numbered parts ([2893474](https://github.com/beyondhumane/arca/commit/2893474631b00af3dc65fdc50d36d3374045b1e7))
* **arca-core:** recreate archived links inside the destination only ([a62fec9](https://github.com/beyondhumane/arca/commit/a62fec9c185d7edce75ee310f88eef3fd433de03))
* **arca-core:** say which formats a desktop install may claim ([68b6290](https://github.com/beyondhumane/arca/commit/68b62900ba9dff36740e9dd2b86a82870fcc8b2c))
* **arca-gui:** add a Benchmark window ([740b70e](https://github.com/beyondhumane/arca/commit/740b70e50a2fc619a846dbd77a849f8de3e59f3e))
* **arca-gui:** add Checksums action for files and archive entries ([2b0a7e4](https://github.com/beyondhumane/arca/commit/2b0a7e403239d6f075ae9928013dc29aadc133e0))
* **arca-gui:** change TAR and 7z archives in place ([2850f04](https://github.com/beyondhumane/arca/commit/2850f04aeff9d6d9633a339c6f0733e9f3356b36))
* **arca-gui:** compare the open archive with another archive or folder ([1eb7a53](https://github.com/beyondhumane/arca/commit/1eb7a53707d34bebf95d09f97c3630747d12c3b6))
* **arca-gui:** edit archive and entry comments ([955f696](https://github.com/beyondhumane/arca/commit/955f6960958ec8fe759104ccae33181f868436a6))
* **arca-gui:** keep TAR links and extract TARs through Destination ([ff8f552](https://github.com/beyondhumane/arca/commit/ff8f552eeaf74038c6c166ad3f09aac529140547))
* **arca-gui:** let the opening of an archive be cancelled ([6fbee79](https://github.com/beyondhumane/arca/commit/6fbee7948468a7067b514b273568bea1b3faac64))
* **arca-gui:** offer RAR password, hidden names, volumes and options ([7a16605](https://github.com/beyondhumane/arca/commit/7a1660578a9f3e8ab9115d145b5888b79627d468))
* **arca-gui:** pick the 7z method in the compress box ([0987ba4](https://github.com/beyondhumane/arca/commit/0987ba45b76ec58457acdeb90479a4104473a363))
* **arca-gui:** repair damaged archives from the window ([728081f](https://github.com/beyondhumane/arca/commit/728081ff572e6149bdc572e8f7f25ef8ce1d2b40))
* **arca-gui:** save archive passwords under a master password ([a4d5b15](https://github.com/beyondhumane/arca/commit/a4d5b156d3a0b2baefcfa8f8c672bdb7cc3f182f))
* **arca-gui:** show a ZIP archive comment in the status line ([e317778](https://github.com/beyondhumane/arca/commit/e3177786ae72ffc5180fcf3d1e4611b980a07d6c))
* **arca-gui:** show that an archive is being opened ([d816288](https://github.com/beyondhumane/arca/commit/d81628824ec2a9dba5becb60847ff17c1f550981)), closes [#105](https://github.com/beyondhumane/arca/issues/105)
* **arca-gui:** split new archives into volumes and open split sets ([ec3aa6d](https://github.com/beyondhumane/arca/commit/ec3aa6d7197525d161dc9bdb09d017e1aa3f1b2e))
* **arca-iso:** read an image from any seekable source ([272bd0a](https://github.com/beyondhumane/arca/commit/272bd0a9690fb9ac328f6e2425c48bf25feb3e47))
* **arca-iso:** stream one entry into a writer ([0faad59](https://github.com/beyondhumane/arca/commit/0faad598e5d05bb8ac1d8cd615151008446d47af))
* **arca-rar:** bound RAR5 volumes by their whole size ([f9cc67a](https://github.com/beyondhumane/arca/commit/f9cc67aff50de9643721f1f70d0eb50f4632e500))
* **arca-rar:** choose RAR 5 filters per region on the streaming path ([4eaf241](https://github.com/beyondhumane/arca/commit/4eaf241c82baba13e9b62ce2d5a88a471024de6b))
* **arca-rar:** create solid, encrypted, multivolume RAR5 with recovery ([09a8152](https://github.com/beyondhumane/arca/commit/09a81528d09a4d8f51765937fa7d9c84eaf35944))
* **arca-rar:** pack and read RAR5 archives in memory ([ad5651a](https://github.com/beyondhumane/arca/commit/ad5651ae63c6412897c8ee679149c4062eac03a5))
* **arca-rar:** read the archive comment ([aadc19f](https://github.com/beyondhumane/arca/commit/aadc19fbdc2b74b5c81ef9fdb27454a0ed3ee4cc))
* **arca-rar:** repair a damaged RAR from its recovery record ([f3f098e](https://github.com/beyondhumane/arca/commit/f3f098e3619f05bf614898d2af74b96e741d33f6))
* **arca-rar:** stream entries into caller-supplied writers ([4f4268e](https://github.com/beyondhumane/arca/commit/4f4268e7a80657c9c61f183e55be05667c1d3d0c))
* **arca-setup:** offer every archive type arca-core reads ([3a0708f](https://github.com/beyondhumane/arca/commit/3a0708f0a13176e80acf1b6e5d239f9e61acf436))
* **arca-setup:** put Arca's ZIP archive under New in the Explorer ([eb6426f](https://github.com/beyondhumane/arca/commit/eb6426fe0b28dc9afe35db6c20505cc86fcfebc5))
* **arca-sfx:** add the self-extractor stub ([274a63a](https://github.com/beyondhumane/arca/commit/274a63aa7a10455ee053f370e2aa10a7c707a94a))
* **arca-stream:** decode a stream read from any reader ([21b3bf1](https://github.com/beyondhumane/arca/commit/21b3bf1db60dcd21d12d990922439861aa5ebb42))
* **arca-stream:** open a damaged stream for salvage ([b5a1f4c](https://github.com/beyondhumane/arca/commit/b5a1f4c9b27113c78458ee0fe4feac12da5b1c93))
* **arca-stream:** open XZ, bzip2 and Zstandard streams split into parts ([552b1a9](https://github.com/beyondhumane/arca/commit/552b1a91708dea4432e2a3cb44b33cfd01062eaf))
* **arca-stream:** read and write standalone gzip files ([187b130](https://github.com/beyondhumane/arca/commit/187b130b917a5913496828ffc9f0748d45d3406b))
* **arca-tar:** copy entries into another tar with their headers ([be02382](https://github.com/beyondhumane/arca/commit/be0238286b779dfd05c8f6486fbf6acd379e55ab))
* **arca-tar:** read and write link targets ([fa35d70](https://github.com/beyondhumane/arca/commit/fa35d70777511ac0abb62eb63a08df76bca48ed0))
* **arca-tar:** read pax comment records ([6ac385a](https://github.com/beyondhumane/arca/commit/6ac385a6dad332022d7fd86e0a6b3033c30c68fe))
* **arca-tar:** salvage the readable entries of a damaged TAR ([d703ba0](https://github.com/beyondhumane/arca/commit/d703ba0f505d7e6e097f42fb7d72a35642e239eb))
* **arca-zip:** create a ZIP into any seekable writer ([008053a](https://github.com/beyondhumane/arca/commit/008053ad50a92ac766762ccb9788044899d2454a))
* **arca-zip:** read archive and entry comments and keep them on rewrite ([a488b51](https://github.com/beyondhumane/arca/commit/a488b51424f20f4a1e794a2e61b5fa5b0c8e29cc))
* **arca-zip:** read entries compressed with bzip2 ([ec5e105](https://github.com/beyondhumane/arca/commit/ec5e105f0d3bcb630934bddc52640e61beb9c96b))
* **arca-zip:** read WinZip AES-128 and AES-192 entries ([4e0fc44](https://github.com/beyondhumane/arca/commit/4e0fc441df19cb92433a991a3636dc6e24fa5709))
* **arca-zip:** rebuild a ZIP from its local headers ([c6b488d](https://github.com/beyondhumane/arca/commit/c6b488d7ae2ed26bea787d485e1b0af3658013f3))
* **arca-zip:** report progress and allow stopping a ZIP repair ([2d14d75](https://github.com/beyondhumane/arca/commit/2d14d75964cb55af73029a5c4a7da0464259dfee))
* **arca-zip:** set archive and entry comments through the rewrite path ([80ee8d5](https://github.com/beyondhumane/arca/commit/80ee8d5c4d0d82eaf7a33cd04d4c2dc3608f6c3e))
* **packaging:** integrate Arca with Linux desktops ([dc237c6](https://github.com/beyondhumane/arca/commit/dc237c6069ec9b44465d5fedf9530e6f5b37e696))
* read and write bzip2 and Zstandard streams ([8aac2f4](https://github.com/beyondhumane/arca/commit/8aac2f4a2f287947c439b86aed911a4c5816be98))
* read CPIO, AR, DEB, RPM, CAB and LZH archives ([93e8ca4](https://github.com/beyondhumane/arca/commit/93e8ca43dc48c9799715d2c2281fbcb35cce6cc7))
* read VHD, VHDX, VMDK, DMG and raw disk images ([ae73b60](https://github.com/beyondhumane/arca/commit/ae73b607a9a687513c35ce383cf4bec90cae6185))


### Bug fixes

* **arca-7z:** check the password before rewriting a partly encrypted 7z ([96f4cb5](https://github.com/beyondhumane/arca/commit/96f4cb53ef477803b6e7917ec397991440b6f8f6))
* **arca-7z:** decode on one thread again ([4b9b867](https://github.com/beyondhumane/arca/commit/4b9b867ad05732da95e8ff1269715fcad9500667))
* **arca-7z:** keep how a renamed folder spells its name ([6d41a77](https://github.com/beyondhumane/arca/commit/6d41a77e7859a14fa9004858d7aa7837e1c2aa72))
* **arca-7z:** let a stop interrupt the look at each file's header ([2fd9e86](https://github.com/beyondhumane/arca/commit/2fd9e86d305b6e665eb4793028a7fa898eee2e8d))
* **arca-7z:** refuse unsafe outputs and additions in a 7z rewrite ([159c208](https://github.com/beyondhumane/arca/commit/159c208723827b752b735c3dea36bd1394c25dcb))
* **arca-bench:** keep the reason a codec is missing out of the table ([07b62d1](https://github.com/beyondhumane/arca/commit/07b62d112dfacad964f2bd2f92249fa3ea491c9c))
* **arca-bench:** name the rated codecs as a sentence would ([baf3afe](https://github.com/beyondhumane/arca/commit/baf3afebc28ad9199f12907886b54bcb1bcbcb62))
* **arca-cli:** drop the ZIP-only repair the merge brought back ([4b1d67b](https://github.com/beyondhumane/arca/commit/4b1d67b273deebfebd1dbe1b69ace1068e6c9af4))
* **arca-cli:** fail a 7z repair that recovers no file ([27f2493](https://github.com/beyondhumane/arca/commit/27f24932d183420ab933efd1fcddfbb13c011836))
* **arca-cli:** honor -j when creating RAR archives ([22f3c94](https://github.com/beyondhumane/arca/commit/22f3c94861f5b5b24d04f17f11924adf97e2b8c6))
* **arca-cli:** keep symbolic links in .tar.bz2 and .tar.zst archives ([d6fcfd3](https://github.com/beyondhumane/arca/commit/d6fcfd36a6e7990dd328d7c9d02344e71261532a))
* **arca-cli:** make self-extractors executable on Unix ([787faed](https://github.com/beyondhumane/arca/commit/787faed41d532edfcba0cd21e963839eb37d07b9))
* **arca-cli:** never leave a short file when a small entry fails to write ([fc7a1aa](https://github.com/beyondhumane/arca/commit/fc7a1aa5f25873b8f55337c55ae8a5f2462042b0))
* **arca-cli:** sanitize names read from a sums file in hash --check ([d6a134a](https://github.com/beyondhumane/arca/commit/d6a134ab98a3bc30c59689714161044580573514))
* **arca-cli:** size TAR headers from the file being read ([73dd3a1](https://github.com/beyondhumane/arca/commit/73dd3a14599e424327fe8fd416a48507080a6c9a))
* **arca-cli:** stop bench --codecs on Ctrl-C in every build and bound -j ([baf5517](https://github.com/beyondhumane/arca/commit/baf55179f169f2b7ae14d16ae5da24378ad6223a))
* **arca-cli:** trust the name of a damaged TAR when repairing it ([879aa0a](https://github.com/beyondhumane/arca/commit/879aa0a4f0b086b7591d8a4d5585fcb345c94e98))
* **arca-cli:** write one of two same-named ZIP entries, not both at once ([a718728](https://github.com/beyondhumane/arca/commit/a7187286fbc519b87bcfda65410da4e77076ff15))
* **arca-core:** add a staged write that never replaces a file ([0838878](https://github.com/beyondhumane/arca/commit/083887838e7864d7f352e3756d63b8ab5fe8e895))
* **arca-core:** extract into a folder reached through a link ([0210ff2](https://github.com/beyondhumane/arca/commit/0210ff295580623888a98aa326fdbb26d0290f1a))
* **arca-core:** extract on Windows into a folder reached through a junction ([1cd0122](https://github.com/beyondhumane/arca/commit/1cd0122ebba2945fff4dc4cda95827e0b17b3c07))
* **arca-core:** keep the old split set until the new one is in place ([69aa2da](https://github.com/beyondhumane/arca/commit/69aa2da8a7836d0f71ba77e34459eefdb9291446))
* **arca-core:** open a lone numbered file as itself and match parts by case ([3cd0344](https://github.com/beyondhumane/arca/commit/3cd0344092caf9dafc830084dfef4d08b580cd95))
* **arca-core:** still refuse a destination that is itself a link ([15a7031](https://github.com/beyondhumane/arca/commit/15a7031e5bde306892929de0e971a3a2776e40ac))
* **arca-core:** turn colons into underscores on Windows ([96ddb28](https://github.com/beyondhumane/arca/commit/96ddb28e23af1d0a3d110daae4631f4f0ab21694))
* **arca-core:** write self-extractors that standard ZIP tools can read ([784a62e](https://github.com/beyondhumane/arca/commit/784a62e052a3711419999ec6d82fac8fa7a16125))
* **arca-disk:** avoid arithmetic overflow on crafted GPT and MFT sizes ([5de85ea](https://github.com/beyondhumane/arca/commit/5de85ead1ff8c854dc0b403715b9c38cb2b03f03))
* **arca-disk:** bound a disk across its partitions and folders ([c7d8a86](https://github.com/beyondhumane/arca/commit/c7d8a86f2fcb34b87104c3d72ec7997b449001f7))
* **arca-disk:** bound disk and file sizes by the structures that hold them ([fe8656d](https://github.com/beyondhumane/arca/commit/fe8656d2b170e879520750157952f61df2fa5025))
* **arca-disk:** cap the DMG chunk cache at sixteen chunks ([34a6719](https://github.com/beyondhumane/arca/commit/34a671935355d5c5cda22079ae402896d2fe5d46))
* **arca-disk:** keep several decoded DMG chunks and bound re-decoding ([25d1cf1](https://github.com/beyondhumane/arca/commit/25d1cf10e56ac6c44ca6b1c5b15eceb8440f138c))
* **arca-disk:** read HFS+ trees and exFAT folders only as far as used ([f4839d5](https://github.com/beyondhumane/arca/commit/f4839d5b33a97b4e22289f7c7b595bed5626b4fb))
* **arca-disk:** remember every NTFS record a failed path walk passes ([5bba7d5](https://github.com/beyondhumane/arca/commit/5bba7d5e8e93d3a68a6bf68a6c0ab3e744a1f45b))
* **arca-disk:** show a raw image when the partition table lists nothing ([93e506f](https://github.com/beyondhumane/arca/commit/93e506f444833eae77e7644abf3e77e68ef7e477))
* **arca-disk:** stop FAT and exFAT chains that loop or cross ([3c9201c](https://github.com/beyondhumane/arca/commit/3c9201cd636906e075ca0e85f5b2ffe614fc8eb7))
* **arca-drag:** declare a dragged file's size only when it is known ([493aec7](https://github.com/beyondhumane/arca/commit/493aec7df7bc8d6bcc1a30d2b25ba1d636804e11))
* **arca-extra:** bound the data blocks a cabinet's folders declare ([af572e5](https://github.com/beyondhumane/arca/commit/af572e5fc1719033bd9d38e0ec78fad260278832))
* **arca-gui:** allow renaming a file on disk to a different case ([496608c](https://github.com/beyondhumane/arca/commit/496608c4e927fb01f485264ebe512b94a46443c7))
* **arca-gui:** compare without sending the open password to the other side ([f7285f2](https://github.com/beyondhumane/arca/commit/f7285f23a31fe0badfd696ada423bac4fa802dc8))
* **arca-gui:** count differences without a plural that breaks at one ([72423ce](https://github.com/beyondhumane/arca/commit/72423ce149dd5a2eb2f26d63b6274ee25714d0f4))
* **arca-gui:** duplicate with Ctrl+D ([c514399](https://github.com/beyondhumane/arca/commit/c514399b92e9a5e599d2bee6806818b87b243327)), closes [#101](https://github.com/beyondhumane/arca/issues/101)
* **arca-gui:** edit a saved password by its place in the list ([0fd6438](https://github.com/beyondhumane/arca/commit/0fd6438013975919b79e0d0b11d8060f44fa154e))
* **arca-gui:** end a selection band when the mouse button comes up ([7b21744](https://github.com/beyondhumane/arca/commit/7b21744a2e8d06293c2c3f59ca181195586b2f95))
* **arca-gui:** extract the later of two same-named ZIP entries, not both ([e193250](https://github.com/beyondhumane/arca/commit/e1932505eb1eabf877d9f7acda75dfc25f96a600))
* **arca-gui:** import File only where the tests still use it ([406f6b6](https://github.com/beyondhumane/arca/commit/406f6b6298321d6cc9ca440eb479720c3c3eb62f))
* **arca-gui:** keep a job's result over the archive comment ([805ad15](https://github.com/beyondhumane/arca/commit/805ad15a50e92868776f9f2a3d8e06dca456a7f2))
* **arca-gui:** keep earlier picks when Ctrl-dragging a band ([2e41fd7](https://github.com/beyondhumane/arca/commit/2e41fd74ae7c7993cf63616b88cefc9c68f6e4f9))
* **arca-gui:** keep saved password tries honest across reopen and lock ([6281d66](https://github.com/beyondhumane/arca/commit/6281d66bb9aac20635d8f618f23a47aa5031c7dd))
* **arca-gui:** keep secret fields out of egui's undo history ([fb2b58b](https://github.com/beyondhumane/arca/commit/fb2b58bb236a36dd5550684cf6aaac604a6ae0c4))
* **arca-gui:** let folders that 7z names without a slash be picked ([9ee8ee7](https://github.com/beyondhumane/arca/commit/9ee8ee77ae1c06727b2b83101d44e27ac87eb3f0))
* **arca-gui:** measure a split archive by all of its parts ([d22e661](https://github.com/beyondhumane/arca/commit/d22e6611b05c631e40da80ad7ef11f0f0b8ab506))
* **arca-gui:** name every reason a link is left out ([0b81bd2](https://github.com/beyondhumane/arca/commit/0b81bd228aa7f54696eea21a04f0463794bae430))
* **arca-gui:** name the benchmark's codecs as the rest of the window does ([acf94c8](https://github.com/beyondhumane/arca/commit/acf94c85ba8759a64b3d92e0b31c2296674daadc))
* **arca-gui:** offer no new password on a part of a split ZIP ([cfba04d](https://github.com/beyondhumane/arca/commit/cfba04df2c34d10a6fac77e56f13a076020580bb))
* **arca-gui:** offer undo only for edits that landed ([28bc7f9](https://github.com/beyondhumane/arca/commit/28bc7f9693f7dec5bf33381fb951338f3aff424f))
* **arca-gui:** paste files copied in Nautilus and Dolphin on Linux ([aa71016](https://github.com/beyondhumane/arca/commit/aa71016d08a37b6e4daeebd56a698dbdf92a36fb))
* **arca-gui:** save a copy of a split archive as one joined file ([3e8193c](https://github.com/beyondhumane/arca/commit/3e8193c37e2e8ccfd18ad0d494a56f159537a198))
* **arca-gui:** say línea de comandos as the rest of the Spanish text does ([70100de](https://github.com/beyondhumane/arca/commit/70100deee8e7ae29cc44630c33edc36e1a49704c))
* **arca-gui:** say only ZIP comments change when a comment is refused ([c8a740e](https://github.com/beyondhumane/arca/commit/c8a740e47793f6da0b774b1163cb10a35c2b526b))
* **arca-gui:** show what a .tar.gz or .tar.xz saved ([46175b8](https://github.com/beyondhumane/arca/commit/46175b847bda398ca2a886550021b364a497456c)), closes [#103](https://github.com/beyondhumane/arca/issues/103)
* **arca-gui:** stop a task that is waiting on a conflict question ([14ee026](https://github.com/beyondhumane/arca/commit/14ee02606ca92c9fe207f220b06f438ab61c3102))
* **arca-gui:** tell weak ZipCrypto checks from the archive itself ([3c85f82](https://github.com/beyondhumane/arca/commit/3c85f821d8c5bd6445f47d533f7d4ac02dbaf97d))
* **arca-gui:** try saved passwords only where they fit every archive ([00837cc](https://github.com/beyondhumane/arca/commit/00837cc928a654de51fbde57da2719bfe305d684))
* **arca-gui:** unlock and write the vault off the window thread ([f385e7b](https://github.com/beyondhumane/arca/commit/f385e7b2b210075920f29151ac473c533f7632bf))
* **arca-rar:** bound in-memory RAR packing and reading like files ([60657b5](https://github.com/beyondhumane/arca/commit/60657b531ecdc9be8710c341c4bcbd6b6c648f3e))
* **arca-rar:** build without the rar feature again ([8a3b1e2](https://github.com/beyondhumane/arca/commit/8a3b1e22fd4599db4a43a934b2f240ad636b2c53))
* **arca-rar:** extract files with the usual permissions ([07410ce](https://github.com/beyondhumane/arca/commit/07410ce04053b209f1a9e5e3ef8cb9de7558b2ae))
* **arca-rar:** measure RAR5 locator offsets from the main header ([47f6a6f](https://github.com/beyondhumane/arca/commit/47f6a6fbba18410aa7bfd75fd482f26c043ad9b1))
* **arca-rar:** never replace an existing file when repairing ([5820f11](https://github.com/beyondhumane/arca/commit/5820f11ca58c515b9b67aefa263c8744ba8bce65))
* **arca-rar:** say why a RAR with damaged headers cannot be repaired ([b1ec100](https://github.com/beyondhumane/arca/commit/b1ec1001446b2d4dc455f38aec9da8849f2de26a))
* **arca-rar:** search every position of a RAR 5 parse's first 64 KiB ([a3b1059](https://github.com/beyondhumane/arca/commit/a3b10593a7f2f43f67f6e79642df74c817856c90))
* **arca-rar:** spool only ciphertext for encrypted members ([cfc82f9](https://github.com/beyondhumane/arca/commit/cfc82f93d705223194c87e1fb2ab6f23dd8425b1))
* **arca-rar:** tweak the checksums of every encrypted volume fragment ([57ac007](https://github.com/beyondhumane/arca/commit/57ac007c9e6cb8f0d488a4624f8c1a6c55408227))
* **arca-setup:** build on Linux and macOS with the New menu name ([1d00546](https://github.com/beyondhumane/arca/commit/1d00546f8fcd14a744f999129456160955743182))
* **arca-setup:** keep the installer safe to interrupt and to point anywhere ([4bc5a15](https://github.com/beyondhumane/arca/commit/4bc5a1536395674495dd1fe2554fb9d87f4bbf33))
* **arca-setup:** remove arca-sfx.exe on uninstall ([7509cc3](https://github.com/beyondhumane/arca/commit/7509cc368f7beb05d8a67654c711d4ff0678ad2e))
* **arca-sfx:** remove the folders a failed extraction created ([b89743f](https://github.com/beyondhumane/arca/commit/b89743fdd9367e4590f8e06c0f0482ea109b0936))
* **arca-sfx:** report without dialogs when -o is given ([e9b6708](https://github.com/beyondhumane/arca/commit/e9b670829256f9040e8be8ba83da33cdf271a7ff))
* **arca-sfx:** use the usual Ukrainian word for self-extracting ([bef8d00](https://github.com/beyondhumane/arca/commit/bef8d00e4f7aafc589e25ad1f03f0a790e25813c))
* **arca-shell:** offer the archive actions for every format Arca reads ([8395318](https://github.com/beyondhumane/arca/commit/839531886bef1af0615e4f9c0e44f51df40cf0c3))
* **arca-stream:** walk Zstandard frames through a buffered reader ([02de1f4](https://github.com/beyondhumane/arca/commit/02de1f4d9edb4dacba6688c9d60bff8a63200a63))
* **arca-tar:** keep the root entry, global headers and links in copies ([c2cb90c](https://github.com/beyondhumane/arca/commit/c2cb90cbf406bd494a7ca32fcae206ed3c5e7fa0))
* **arca-tar:** let a salvage be stopped inside a large entry ([6977552](https://github.com/beyondhumane/arca/commit/69775521edc9e07760ebc0ec8899932c5a010e66))
* **arca-tar:** read GNU and pax long names, and tarballs made from "." ([e892560](https://github.com/beyondhumane/arca/commit/e892560486a79b9fdd963d0bec91177dfe2823e9)), closes [#102](https://github.com/beyondhumane/arca/issues/102)
* **arca-tar:** report cut archives, and stop writing links as empty files ([87ba194](https://github.com/beyondhumane/arca/commit/87ba194c0e828a0944a469da97de795fcbe3b630))
* **arca-tar:** write sizes past 8 GiB, long names and non-ASCII names ([38cafb2](https://github.com/beyondhumane/arca/commit/38cafb286b329ba595813a9086b5b103c7153932))
* **arca-xz:** charge a parallel .xz block for a window twice its size ([5c475fb](https://github.com/beyondhumane/arca/commit/5c475fb0d9cdb1616bea1a4c92555d066e118a55))
* **arca-xz:** keep XZ blocks decoded before one that cannot be read ([ab860ca](https://github.com/beyondhumane/arca/commit/ab860ca2287483aa70375e050a8f81ca08d2d500))
* **arca-xz:** return LZMA2 gather errors after the runs before them ([874ad29](https://github.com/beyondhumane/arca/commit/874ad293b7cd701a772c232534bf2904e45ba8b4))
* **arca-zip:** bound decompression and reject overlapping entries ([5739249](https://github.com/beyondhumane/arca/commit/5739249e25b101382ea944c64fd9a63c6b656d5f))
* **arca-zip:** bound repair work on hostile headers and keep partial results ([50e3147](https://github.com/beyondhumane/arca/commit/50e3147b0df2889685ef2803af15940c09fb10ea))
* **arca-zip:** carry the directory AES strength to every extraction path ([5649827](https://github.com/beyondhumane/arca/commit/564982742da2b2be6ef27d7e20d47d7a8fd912e8))
* **arca-zip:** copy untouched entries verbatim when rewriting ([ca058ef](https://github.com/beyondhumane/arca/commit/ca058ef9f08034c99bb5e39a64627272d46cf952))
* **arca-zip:** fall back to AES-256 when no header gives the key size ([318863c](https://github.com/beyondhumane/arca/commit/318863c2a42fbd9389ff751ace65dae59872a872))
* **arca-zip:** give a streamed entry the whole in-flight budget ([f4523a2](https://github.com/beyondhumane/arca/commit/f4523a2a37866aa7557260b57fc4a54bab897305))
* **arca-zip:** keep repair linear on archives with many entries ([94896e6](https://github.com/beyondhumane/arca/commit/94896e62f14e010ca0f674559dfd7336559a3cd7))
* **arca-zip:** record the size actually read for in-memory entries ([502fcaa](https://github.com/beyondhumane/arca/commit/502fcaa814ebb643ead6a50b3c2b525f672ef563))
* **arca-zip:** take the AES key size from the directory when the local field is gone ([e72e8d2](https://github.com/beyondhumane/arca/commit/e72e8d21fc0e4e2e338a0dfc3eb991b55dd217b4))
* **arca-zip:** tell the real end record from a fake one in the comment ([06634b1](https://github.com/beyondhumane/arca/commit/06634b10f8bba25bd1fdeb0be32f90539aab0035))
* keep existing files until a ZIP entry has extracted ([b0961ac](https://github.com/beyondhumane/arca/commit/b0961acef4302fad401918a18c242c1c3bcd4176))
* keep the execute bit of programs extracted from a tar ([158aa36](https://github.com/beyondhumane/arca/commit/158aa361bc8d961045e2f130acc82bfcba9feb71))
* name sizes in KiB, MiB and GiB ([b0aab26](https://github.com/beyondhumane/arca/commit/b0aab26d33358810c68efd62ff1d96ca84c39fa8)), closes [#104](https://github.com/beyondhumane/arca/issues/104)
* never lose an existing archive when creating one ([7d37acb](https://github.com/beyondhumane/arca/commit/7d37acbbed96e0e199885ff5b966e20cdd721f10))
* **packaging:** use the window's Ukrainian word for folder ([cca36fd](https://github.com/beyondhumane/arca/commit/cca36fd0daef133f25804eb830e5858b443e4dd2))
* record real dates and permissions when making a tar ([e468ed6](https://github.com/beyondhumane/arca/commit/e468ed601dc2247de1fb68d8ea13e22d747a0c30))
* refuse NTFS stream names and trash links as links ([092e6c6](https://github.com/beyondhumane/arca/commit/092e6c62c4376ec184c84429ae41cf5032eb34e8))
* **repair:** refuse an existing output for every format ([a0a55d8](https://github.com/beyondhumane/arca/commit/a0a55d807833efee1f83e25f5d7228261d2f3661))
* **windows:** take back the ISO registration when it is not chosen again ([617a311](https://github.com/beyondhumane/arca/commit/617a3112af60c97391db377fd23f5e384783935d))


### Performance

* **arca-7z:** compress in solid blocks on every core, with BCJ for programs ([f62e151](https://github.com/beyondhumane/arca/commit/f62e151cdcda9bf784c0d9659c827fbce4d0c10e))
* **arca-7z:** decode LZMA2 runs on several threads, within a bound ([236d4db](https://github.com/beyondhumane/arca/commit/236d4dba5fcee4a52acc30c4b6691a53ae66d66f))
* **arca-cli:** take file sizes and times from the folder listing ([a3cdc88](https://github.com/beyondhumane/arca/commit/a3cdc8818aa236e2215e43cb287eca05ecb1e561))
* **arca-gui:** build the file list once per change, not per frame ([c37076e](https://github.com/beyondhumane/arca/commit/c37076e71795e69b967a27c638ef4ee8cd04cb63))
* **arca-gui:** extract a ZIP through one reader per thread ([db0cca1](https://github.com/beyondhumane/arca/commit/db0cca1867e4202e5080375e8012cdcb72d23a35))
* **arca-gui:** keep the window drawing while dialogs work ([458f879](https://github.com/beyondhumane/arca/commit/458f8792c94f35a5afb153e3393dd81ec998accf))
* **arca-gui:** read drives and places off the drawing thread ([3d44f7e](https://github.com/beyondhumane/arca/commit/3d44f7e0329c2611bde6025e394e21f4ff1e7f59))
* **arca-gui:** redraw the opening indicator at 30 frames a second ([2c933ca](https://github.com/beyondhumane/arca/commit/2c933ca289646a2e6d574baa84f86842d998b157))
* **arca-gui:** reuse the folder listing's metadata when walking sources ([b4cd16d](https://github.com/beyondhumane/arca/commit/b4cd16db14cd95799f40959c6918c759e15e5cf4))
* **arca-gui:** stop redoing listing and report work every frame ([0c49538](https://github.com/beyondhumane/arca/commit/0c495389941680313a163595e1e1d85517ad65e9))
* **arca-gui:** stop redrawing when nothing on screen moves ([c00927e](https://github.com/beyondhumane/arca/commit/c00927e4647aa7aa526267e8f69248f835fd764e))
* **arca-rar:** apply RAR 5 data filters from level 5 on ([40f253c](https://github.com/beyondhumane/arca/commit/40f253c3ece2156b167844493b1b0285ed41ccdb))
* **arca-rar:** buffer the writes to a single archive's staging file ([2c4e246](https://github.com/beyondhumane/arca/commit/2c4e2463feb19a8b978fe03b47f05374aaf911b4))
* **arca-rar:** check a password on the first encrypted file only ([94bb0cb](https://github.com/beyondhumane/arca/commit/94bb0cb102b4e1161f102b003ab152b2cb643f6c))
* **arca-rar:** create RAR on every core, and Normal ten times faster ([de2702c](https://github.com/beyondhumane/arca/commit/de2702c829260df8f5c3151f8020cb4a70db0e07))
* **arca-rar:** derive one encryption key per password and archive ([d38a7ad](https://github.com/beyondhumane/arca/commit/d38a7ad922afd7b4b1cab30f79605b3afd3785ca))
* **arca-rar:** keep small RAR member payloads in memory ([54b192a](https://github.com/beyondhumane/arca/commit/54b192a088e266088175323fd2f90885152a2081))
* **arca-rar:** lighten the parse at RAR 5 levels 4 and 5 ([75c7b26](https://github.com/beyondhumane/arca/commit/75c7b2676c7e97399310a0d7a9334ee6c9cf9e7c))
* **arca-rar:** resolve only directory sources against the output folder ([0570df4](https://github.com/beyondhumane/arca/commit/0570df4a1d2289e298d83c25eea49aba134e75b8))
* **arca-rar:** search RAR 5 runs that carry history with the tree ([dec29c3](https://github.com/beyondhumane/arca/commit/dec29c313a43b9c6f69148545163d9a82e327438))
* **arca-rar:** settle the RAR 5 parse's remembered distances once per position ([34297d0](https://github.com/beyondhumane/arca/commit/34297d0e15253e6f1fe99bbaaaf4ef691fc3b3c0))
* **arca-rar:** size the RAR 5 match finders' hash tables to the window ([718653c](https://github.com/beyondhumane/arca/commit/718653cb18cac67ef2f9e1a3f529ac43ce7923c4))
* **arca-rar:** step over RAR 5 input that keeps finding no match ([1094d7b](https://github.com/beyondhumane/arca/commit/1094d7b05432070332ecaf73c1fad54c91c98c51))
* **arca-xz:** compute XZ CRC32 and CRC64 by slicing-by-8 ([612827b](https://github.com/beyondhumane/arca/commit/612827b340057376bbe3e2d8beb2403acecbdaf8))
* **arca-xz:** decode the blocks of a multi-block .xz in parallel ([855bd6e](https://github.com/beyondhumane/arca/commit/855bd6ea56fc86ba91d5a5959c72dc4bc2964e14))
* **arca-zip:** drop the Zip64 placeholder from in-memory entries ([b490736](https://github.com/beyondhumane/arca/commit/b490736514a76db3fd1f39d5cba8392a770f0cc3))
* **arca-zip:** keep one compressor per thread for in-memory entries ([c8f2f0a](https://github.com/beyondhumane/arca/commit/c8f2f0ac907d192412b677823f5a0f959f99e9a3))
* **arca-zip:** write entries while later ones are still compressing ([cee0372](https://github.com/beyondhumane/arca/commit/cee0372dd55bab0c10918c142ae84257c02cb466))
* **arca-zip:** write in-memory entries without seeking back ([8810056](https://github.com/beyondhumane/arca/commit/8810056915575068297cac0b1bc1a7784a1b2715))


### Documentation

* **arca-cli:** say in the help that a repair output must not exist ([2a4afd9](https://github.com/beyondhumane/arca/commit/2a4afd9aafcaf21857231983169ac493dd6e07cd))
* **arca-rar:** cite reproducible figures in the RAR 5 finder comments ([d5bbc63](https://github.com/beyondhumane/arca/commit/d5bbc63c4adc05601278c88d0c6b5a51a1cff0f5))
* **arca-rar:** describe the level 4 and 5 parse as it was measured ([8a5ecdf](https://github.com/beyondhumane/arca/commit/8a5ecdfdf585c281d6f5b4326f92c78925996c26))
* **arca-rar:** say how the key-derivation benchmark input is made ([9d21f0f](https://github.com/beyondhumane/arca/commit/9d21f0fa64cebd4b361f18df8879a63da03825ae))
* bring the Spanish shortcut guide up to date ([7689bf3](https://github.com/beyondhumane/arca/commit/7689bf302025a02ec7cebe9808affdf33f825d47))
* correct how diff treats backslashes and single streams ([71bbb01](https://github.com/beyondhumane/arca/commit/71bbb01c0d503f54a991cf024aa994a803cd2569))
* describe changing TAR and 7z archives in place ([0ef30fc](https://github.com/beyondhumane/arca/commit/0ef30fcfd3b1b9cffc9c4b2ab59cdcbfa632537b))
* describe how TAR links are stored and recreated ([db16fbc](https://github.com/beyondhumane/arca/commit/db16fbcfd5b156d5fe89d62da43596748156a10e))
* describe split replacement, lone parts, SFX reading and repair limits ([d592129](https://github.com/beyondhumane/arca/commit/d592129bec939dcd2da0615ae3c943c21f365f5e))
* describe the file associations and desktop integration ([e9d14a9](https://github.com/beyondhumane/arca/commit/e9d14a96b0db2ee9a0cfbaaa83fdf913df935d21))
* document 7z methods, their parameters and filters ([c29342f](https://github.com/beyondhumane/arca/commit/c29342fab587bd1c4c085f9e01d24a83d907971e))
* document bzip2 and Zstandard streams ([943508f](https://github.com/beyondhumane/arca/commit/943508f245a435dd6f7ef5aac4af247e1438ded4))
* document comment editing and repair for every format ([65fa2b6](https://github.com/beyondhumane/arca/commit/65fa2b6e813ece6002566b35d10ff7e522438fd0))
* document comparing archives and folders ([a0f455c](https://github.com/beyondhumane/arca/commit/a0f455cfc539ddbd1c4466cba6737bc1e24f30e4))
* document saved passwords and the vault format ([f428cb3](https://github.com/beyondhumane/arca/commit/f428cb3f8e8c3ab19ba4e03f54a1f076addcc1de))
* document solid, encrypted, multivolume RAR5 creation ([21b1d12](https://github.com/beyondhumane/arca/commit/21b1d12a557d8c98e1c735c0f359bf5874fb1af6))
* document split volumes and self-extracting programs ([9144986](https://github.com/beyondhumane/arca/commit/914498645458c89d6b5ca508cc438d990a798125))
* document standalone gzip files ([cf5d951](https://github.com/beyondhumane/arca/commit/cf5d951ddea1185b5d0592bf2648bdd5ddef85b4))
* document the codec benchmark and its rating ([401b03e](https://github.com/beyondhumane/arca/commit/401b03ebcddc11612e444aa2a9480e97ee8e9326))
* document the CPIO, AR, DEB, RPM, CAB and LZH readers ([8ce3bd8](https://github.com/beyondhumane/arca/commit/8ce3bd8ca154cdb4fc21de395ab7cd904b4173ee))
* document the disk image readers ([dee57cd](https://github.com/beyondhumane/arca/commit/dee57cda95917f06c5ce99cb41072d68e88dfd7b))
* explain how to run the competitive benchmark ([ec7dc6f](https://github.com/beyondhumane/arca/commit/ec7dc6f2ff125dbe85b0a0f9ddadbe4f192ec1f2))
* explain how ZipCrypto archives use saved passwords ([dcdfdfe](https://github.com/beyondhumane/arca/commit/dcdfdfe9aae85c2339289a59f1f5696a55fbc1eb))
* link the Spanish comments section without an accented anchor ([4ee32e8](https://github.com/beyondhumane/arca/commit/4ee32e894cfa3bd755e06fba318d87e52e891fd9))
* list the manual checks to run before 1.0 ([720512e](https://github.com/beyondhumane/arca/commit/720512e2bead245daa4afbf53e43c3ccb79fc09e))
* list the new formats where the guide lists formats ([62abd51](https://github.com/beyondhumane/arca/commit/62abd512906bb57a9f6ef5926b00f4b668d86f0f))
* make the published benchmark commands run as written ([cbd6068](https://github.com/beyondhumane/arca/commit/cbd6068fe22aefb94390f1248464483c704808f8))
* mention ZIP comments and AES-128/192 reading ([a5c1d5f](https://github.com/beyondhumane/arca/commit/a5c1d5f221509267c01df54d2df1ac05f249b4a7))
* name the installer that takes --iso by how it is built ([8653900](https://github.com/beyondhumane/arca/commit/8653900bce608278bfe4abb7304838ce83f8a38f))
* note what filters cost on media and random data ([eeaf3c1](https://github.com/beyondhumane/arca/commit/eeaf3c186819edb72af05385b1f3b2d0c04b9fd2))
* publish LZMA and LZMA2 timings against xz ([41b105b](https://github.com/beyondhumane/arca/commit/41b105b74bbe47ccbbda3cd76fe55e8f9beb74cb))
* publish RAR 5 creation figures against WinRAR ([0df3a93](https://github.com/beyondhumane/arca/commit/0df3a9362a01d3b0d2e2c7edaebf7887b68da1c2))
* publish RAR 5 data filter figures against WinRAR ([426ed0d](https://github.com/beyondhumane/arca/commit/426ed0dd6d44e6fa076c4d33bc47293c0b4336c6))
* publish RAR small-file figures with in-memory spools ([1d7003b](https://github.com/beyondhumane/arca/commit/1d7003b205c6f847bd96359d3dfd2dc0af7d003b))
* publish the small-file creation and Deflate size measurements ([5d196c0](https://github.com/beyondhumane/arca/commit/5d196c0f362928d356af8ed344ea8d2de2e278e4))
* say how damaged RAR volumes and one-volume sets are repaired ([e1fa144](https://github.com/beyondhumane/arca/commit/e1fa144c65affd64a3a235651c6427d987c32c74))
* say that exit status 130 needs a build with RAR ([1aa1e68](https://github.com/beyondhumane/arca/commit/1aa1e68676ced2c62e9e8af091f3a9ce44163a07))
* say that multi-block .xz and LZMA2 .7z extract in parallel ([558656d](https://github.com/beyondhumane/arca/commit/558656dc9555aeaad48bd56cb5fd79c3a8941c9b))
* say that replacing a hard-linked TAR entry is refused too ([4bc4d0f](https://github.com/beyondhumane/arca/commit/4bc4d0f9e8158d8cf71561ee0583f0ddbc5b7950))
* take GNU tar long names and solid 7z off the roadmap ([ba91703](https://github.com/beyondhumane/arca/commit/ba917031a8ecf06df7cb8be486cd9ceffad23865))


### Maintenance

* release 1.0.0 ([96950cd](https://github.com/beyondhumane/arca/commit/96950cdbd8de07fb531467bd6d695c328e6bc7bd))

## [0.10.0](https://github.com/beyondhumane/arca/compare/v0.9.0...v0.10.0) (2026-11-12)


### Features

* **arca-drag:** drag out the way the Explorer does ([a1021e7](https://github.com/beyondhumane/arca/commit/a1021e7911d0012702cce35a8af6984494932801))
* **arca-gui:** add Ukrainian ([75c0ded](https://github.com/beyondhumane/arca/commit/75c0ded6c30c71a9f79b8f2a620c9ad268b71d94))
* **arca-gui:** answer the Explorer's keyboard shortcuts ([523237b](https://github.com/beyondhumane/arca/commit/523237b34c0ef074153d354e2135dcc888ab35fe))
* **arca-gui:** copy and paste files through the Linux clipboard ([9368e52](https://github.com/beyondhumane/arca/commit/9368e529922eee8060bdf7c2058157b1f32efca2))
* **arca-gui:** go back and forward with the mouse's side buttons ([062bbe5](https://github.com/beyondhumane/arca/commit/062bbe5389daa0a5cb33cbf1b46b7306966064b4))
* **arca-gui:** open in the details view by default ([8e67bdb](https://github.com/beyondhumane/arca/commit/8e67bdb9f9b198a254bd2341ceddf5ef44031e97))
* **arca-gui:** select a folder with one click and open it with two ([8309634](https://github.com/beyondhumane/arca/commit/83096349ac2067d050a1a7a5f5680fb23d694cc4))
* **arca-gui:** show drags out of an archive in Operations ([0851ca6](https://github.com/beyondhumane/arca/commit/0851ca66702e47001acf9768854c4e36363d6bde))
* **arca-gui:** show large clipboard copies in Operations ([6332c74](https://github.com/beyondhumane/arca/commit/6332c7476b2c70b80a0c9408472e75dc1652c940))
* **site:** list every release file and show sizes in MiB ([#61](https://github.com/beyondhumane/arca/issues/61)) ([ec8403a](https://github.com/beyondhumane/arca/commit/ec8403a6b562351d151038aa7d1f9e73ff602719))
* **zip:** add ExtractionReader with buffer-preserving seeks ([e95e796](https://github.com/beyondhumane/arca/commit/e95e796146f2c991ec865dc7e64e3a533cbb4147))


### Bug fixes

* **arca-core:** read and write ZIP times in the local time zone ([4471e99](https://github.com/beyondhumane/arca/commit/4471e996d44713dbbcd0d65e98cb89b0b01daa53))
* **arca-drag:** end drags out of an archive cleanly ([3183f4a](https://github.com/beyondhumane/arca/commit/3183f4a5e7b856bec59559f1d2d187312118b9bf))
* **arca-gui:** build the drag-out texts away from Windows without warnings ([b8a2fab](https://github.com/beyondhumane/arca/commit/b8a2fab9cd0c8b332d33ea0f17df6707716eebf9))
* **arca-gui:** do not rename the parent folder with F2 on ".." ([c2b2bf5](https://github.com/beyondhumane/arca/commit/c2b2bf5b3d09939a661233969f2451f49bb8ac3a))
* **arca-gui:** drag rows out without ticking them and drop files on disk ([aac3991](https://github.com/beyondhumane/arca/commit/aac3991dfbdf19bf35407602da060077490683db))
* **arca-gui:** hide the drag chip before the system drag takes over ([0b5b246](https://github.com/beyondhumane/arca/commit/0b5b2463e9c0aba1b7dbe0b4a9bbf01781aa3f56))
* **arca-gui:** keep Alt shortcuts from jumping to a row ([77dfdd9](https://github.com/beyondhumane/arca/commit/77dfdd9152cab30c0ff5f1e5f131a8cbc700ab57))
* **arca-gui:** keep the mouse side buttons out of dialogs and typing ([233edfe](https://github.com/beyondhumane/arca/commit/233edfe6c810306c77c4735c1aeed646b145242f))
* **arca-gui:** keep the real error when an AppImage update fails ([#77](https://github.com/beyondhumane/arca/issues/77)) ([33e5229](https://github.com/beyondhumane/arca/commit/33e5229eda61ac738ba280e8112a4c9294ddb294))
* **arca-gui:** keep the undo copy when it is the only one left ([3c21ed5](https://github.com/beyondhumane/arca/commit/3c21ed5dfd1afbcf61345080579ca9e542ba2bc7))
* **arca-gui:** leave the parent-folder row out of the visible count ([4372ff6](https://github.com/beyondhumane/arca/commit/4372ff6d1d2b5a1b959df8288d355d087e8c2ff8))
* **arca-gui:** leave the top of the tree out of a drag on Linux too ([6a0c7a3](https://github.com/beyondhumane/arca/commit/6a0c7a3fd7979c6cf4e8099c6d225c80e6167aba))
* **arca-gui:** let the keyboard work the Shift+F10 menu ([b426ef8](https://github.com/beyondhumane/arca/commit/b426ef85149d9ffdd6253f3b3568a0c6fd7543ad))
* **arca-gui:** make copy, cut and paste hold up ([a3c732a](https://github.com/beyondhumane/arca/commit/a3c732a4d9d401a71c258593a8aec981ecab6188))
* **arca-gui:** make the window usable with a screen reader and the keyboard ([b70fb0b](https://github.com/beyondhumane/arca/commit/b70fb0bec8bbaad4b2919b0fd7631c534ed9f318))
* **arca-gui:** never truncate the archive when saving a copy onto it ([b552621](https://github.com/beyondhumane/arca/commit/b55262134a47fda1adcfd92fdf7ac4267f8dc544))
* **arca-gui:** open the extraction folder picker beside the archive ([016740c](https://github.com/beyondhumane/arca/commit/016740c21dc118b334753ff4bc2b12a0b4d7cc79))
* **arca-gui:** paste copies from an archive in the Explorer ([f81fad6](https://github.com/beyondhumane/arca/commit/f81fad6e9980dbc5ac7986c624eeb59a770f1ffe))
* **arca-gui:** persist the defaults for new archives ([#68](https://github.com/beyondhumane/arca/issues/68)) ([0d32b70](https://github.com/beyondhumane/arca/commit/0d32b70850a441b08ee99cdb7ba62952a461d9cb))
* **arca-gui:** remember extracting into a subfolder ([0bcebfc](https://github.com/beyondhumane/arca/commit/0bcebfc1c5c943c0966a04e40d7f7072302434cd))
* **arca-gui:** remove the copy kept for undo once it cannot be used ([49912e8](https://github.com/beyondhumane/arca/commit/49912e883d32ad2094808063354e73ad9277cd43))
* **arca-gui:** rename with F2 in folders on disk too ([7121be0](https://github.com/beyondhumane/arca/commit/7121be03974f8263cd55327ab8cea88fed40ac78))
* **arca-gui:** report a cancelled conflict prompt as a stop ([#65](https://github.com/beyondhumane/arca/issues/65)) ([0ff16cc](https://github.com/beyondhumane/arca/commit/0ff16cc999075ed5fd5d462e6a83359db099a9b8))
* **arca-gui:** say why a disk copy or move failed ([#67](https://github.com/beyondhumane/arca/issues/67)) ([2445b1a](https://github.com/beyondhumane/arca/commit/2445b1a40d193584cfe51726baf43871d259a749))
* **arca-gui:** share copy, cut and paste on disk with the Explorer ([86fce0b](https://github.com/beyondhumane/arca/commit/86fce0b09037d233814d9f49461c574001381519))
* **arca-gui:** show dates in local time ([be58999](https://github.com/beyondhumane/arca/commit/be589990aa93b54a4249a8245e39962af03d55cf))
* **arca-gui:** spell the Spanish interface with its accents and counts ([064099f](https://github.com/beyondhumane/arca/commit/064099f3d9d4d354634cac690600a504dbd9f24f))
* **arca-gui:** start drags and selection boxes with the left button only ([b48377d](https://github.com/beyondhumane/arca/commit/b48377dab6fa02531dfa87b88a07e4d8f0a7c096))
* **arca-gui:** take a pending cut back with Esc ([d7db35c](https://github.com/beyondhumane/arca/commit/d7db35c5e2ba4b80e28230358e67ab55c756bc0a))
* **arca-setup:** report best-effort step failures and uninstall leftovers ([#81](https://github.com/beyondhumane/arca/issues/81)) ([1068edf](https://github.com/beyondhumane/arca/commit/1068edf157a66c857173b9c1deda22b520b9a059))
* **arca-zip:** keep each entry's DOS time when rewriting an archive ([887c834](https://github.com/beyondhumane/arca/commit/887c83434649128c2709e8daf16f031fa02eeb61))
* **arca-zip:** read the exact modification time from extra fields ([31eec41](https://github.com/beyondhumane/arca/commit/31eec418e0b0c1c855f9f807568bf8ff69c89ddb))
* restore modification times when extracting ([8b62c9f](https://github.com/beyondhumane/arca/commit/8b62c9fa08811d65917ae74fecc9825beb96ab6a))


### Performance

* **arca-gui:** ask the Linux clipboard for files at most twice a second ([9d64264](https://github.com/beyondhumane/arca/commit/9d6426480ea5b4b5ace74b6fba40237a3565604e))
* **cli:** reuse one ZIP reader per chunk and skip repeated directory work ([ca0440d](https://github.com/beyondhumane/arca/commit/ca0440d30782a88e6fd98e46f50e765518dc8794))

## [0.9.0](https://github.com/beyondhumane/arca/compare/v0.8.2...v0.9.0) (2026-10-17)


### Features

* **arca-gui:** Arca is now a file explorer and an archiver in one window. It starts in the folder you left it in, browses the disk like any explorer and opens ZIP, 7z, TAR, RAR and ISO archives in place when you double-click them ([#52](https://github.com/beyondhumane/arca/issues/52)) ([de20c20](https://github.com/beyondhumane/arca/commit/de20c205e3a4c516c6c4cd9bb5bcfc9b21fd3d50))
* **arca-gui:** the window moves from GPUI to egui/eframe over OpenGL: a smaller binary, less memory, the same startup, and GPUI leaves the workspace ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** Panes view with one folder per pane, each with Reload, Up, Sort, Filter and Close; settings to open folders in the next pane, to peek into folders on hover, and for the focus to follow the pointer; Details and Flat views stay ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** right-click menu on files and folders: new folder with selection, open, open with, quick preview, cut, copy, paste, duplicate, rename, move to, copy to, compress, copy path, copy name, properties, move to Trash and permanently delete ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** Devices lists the real volumes (removable, under /media, /run/media or /mnt, or not mounted yet) and offers Mount, Unmount, Format and Set label through UDisks ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** preview panel with the file's icon, size, date and MIME type, text with line numbers and syntax highlighting, hex and images, line wrapping and "open with the system application" ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** redesigned compress box: editable destination, automatic extension, format and method dropdowns, 0-9 level slider, password with hidden names for 7z, and a content list ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** update dialog with the release notes, installed and available versions and a link to the release; the update downloads and installs from inside the app on Windows, macOS and Linux (installer, tar.gz or AppImage) ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** search palette (Ctrl+K), themes (fifteen built in, plus custom theme files), fonts, text size, motion switch and an own title bar ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-gui:** the sidebar shows or hides with one button and shrinks to icons on its own when the window is narrow ([#52](https://github.com/beyondhumane/arca/issues/52))
* **arca-cli:** `--level` accepts 0-9 as well as store, fast, normal and best ([#52](https://github.com/beyondhumane/arca/issues/52))


### Bug fixes

* **arca-gui:** skip dot folders in search on every platform ([#60](https://github.com/beyondhumane/arca/issues/60)) ([a03a7b6](https://github.com/beyondhumane/arca/commit/a03a7b6c4a1cbdb9a651e080ea42dc7b05430af3))
* **packaging:** name the launcher icon dev.beyondhumane.Arca ([#56](https://github.com/beyondhumane/arca/issues/56)) ([e8a0597](https://github.com/beyondhumane/arca/commit/e8a059775fc29cb7d501d09865bb2160f155ce72))
* **site:** give inline SVG icons and the logo image an intrinsic size ([#49](https://github.com/beyondhumane/arca/issues/49)) ([3627457](https://github.com/beyondhumane/arca/commit/36274574b71128ad02b3aea87f7daa6809608329))
* **site:** keep download cards aligned on mobile ([#51](https://github.com/beyondhumane/arca/issues/51)) ([a0e2282](https://github.com/beyondhumane/arca/commit/a0e22820d30b8f150f73aaaadc1a0c318ce79f21))


### Maintenance

* release 0.9.0 ([#59](https://github.com/beyondhumane/arca/issues/59)) ([ec94058](https://github.com/beyondhumane/arca/commit/ec94058ef264611014e819e4731ed7293a749494))

## [0.8.2](https://github.com/beyondhumane/arca/compare/v0.8.1...v0.8.2) (2026-10-05)


### Maintenance

* release 0.8.2 ([#47](https://github.com/beyondhumane/arca/issues/47)) ([f568097](https://github.com/beyondhumane/arca/commit/f568097f26ee4b40ebd682730158201206500e81))

## [0.8.1](https://github.com/beyondhumane/arca/compare/v0.8.0...v0.8.1) (2026-10-04)


### Bug fixes

* detect nested and output folders through symlinks and on Windows ([#44](https://github.com/beyondhumane/arca/issues/44)) ([63cddd7](https://github.com/beyondhumane/arca/commit/63cddd7501c5305a772c31780a32d503703675e9))

## [0.8.0](https://github.com/beyondhumane/arca/compare/v0.7.2...v0.8.0) (2026-10-04)


### ⚠ BREAKING CHANGES

* **7z:** arca-core's Method gains LZMA/LZMA2/Bzip2 variants and Format moves to arca_core::Format; downstream code that matched exhaustively or defined its own Format must migrate.
* **rar:** Entry.crc32 is now Option<u32>; use Some for known ZIP CRCs and None for unavailable checksums. Method::code() now returns Result<u16> so callers must propagate or handle errors for non-ZIP methods.

### Features

* **7z:** Add encrypted 7z support to CLI and desktop ([#26](https://github.com/beyondhumane/arca/issues/26)) ([7e6917f](https://github.com/beyondhumane/arca/commit/7e6917f098c3e3474a9482b12fbc84caeb9806f6))
* **arca-gui:** add a column workspace with integrated previews ([#27](https://github.com/beyondhumane/arca/issues/27)) ([3a99198](https://github.com/beyondhumane/arca/commit/3a991986c35eb743ca9d606c9ebd63b07b4ba7ad)), closes [#13](https://github.com/beyondhumane/arca/issues/13)
* **arca-gui:** Align desktop themes with the Arca brand ([#11](https://github.com/beyondhumane/arca/issues/11)) ([ca00024](https://github.com/beyondhumane/arca/commit/ca0002402fb984929cefdef216b3cb11f70daae3))
* **arca-gui:** open on the local disk like a file explorer ([#39](https://github.com/beyondhumane/arca/issues/39)) ([7fed577](https://github.com/beyondhumane/arca/commit/7fed577a302a56017dc0dcb37fef01863f17e3c3))
* **arca-gui:** restyle the explorer shell and Settings after Strata ([#41](https://github.com/beyondhumane/arca/issues/41)) ([b0ba10a](https://github.com/beyondhumane/arca/commit/b0ba10a1e0868f9e80e31fe1b4a00a1c3f41a8ed))
* **arca-gui:** run operations from a queue with a floating progress panel ([#40](https://github.com/beyondhumane/arca/issues/40)) ([c6a7458](https://github.com/beyondhumane/arca/commit/c6a74587dee159b20c3ca955deabeef46647190f))
* **iso:** read ISO 9660 images, read-only ([#36](https://github.com/beyondhumane/arca/issues/36)) ([b994ef6](https://github.com/beyondhumane/arca/commit/b994ef6707082152abf630b64d9357211545b4e2))
* **nix:** add a flake that builds arca and arca-gui from source ([#32](https://github.com/beyondhumane/arca/issues/32)) ([4e8ee69](https://github.com/beyondhumane/arca/commit/4e8ee699f1188403e0fff84dff23ff378eca74af))
* open ZIP-based containers and CBR as read-only formats ([#34](https://github.com/beyondhumane/arca/issues/34)) ([ae10fdb](https://github.com/beyondhumane/arca/commit/ae10fdb5f4962e01f10cbed2f2799b4ae1db380d))
* **rar:** Add opt-in read-only RAR support ([#12](https://github.com/beyondhumane/arca/issues/12)) ([c8918c8](https://github.com/beyondhumane/arca/commit/c8918c8f7d9804a98cda45aaf84f8e7483082150))
* **rar:** Enable multivolume reading and safe RAR5 creation ([#28](https://github.com/beyondhumane/arca/issues/28)) ([415c662](https://github.com/beyondhumane/arca/commit/415c662ca893d424d1c626acd38915a64ab7e4ae))
* read and create XZ streams and TAR.XZ archives ([#38](https://github.com/beyondhumane/arca/issues/38)) ([db7a49a](https://github.com/beyondhumane/arca/commit/db7a49ab2b811f02942ca295e768ae4b22518bbc)), closes [#18](https://github.com/beyondhumane/arca/issues/18)
* **release:** publish an AppImage, .deb and .rpm for Linux x86_64 and arm64 ([#31](https://github.com/beyondhumane/arca/issues/31)) ([c3103f2](https://github.com/beyondhumane/arca/commit/c3103f2ccf5d792b7e8f28cb9a8d8e51307407a4))
* **site:** add landing page, Markdown guide and Pages deployment ([#2](https://github.com/beyondhumane/arca/issues/2)) ([a57e17d](https://github.com/beyondhumane/arca/commit/a57e17d82019e453dfc8cc0877da036b7e4fa984))
* **site:** prerender every page with real URLs and SEO metadata ([#7](https://github.com/beyondhumane/arca/issues/7)) ([01b26e8](https://github.com/beyondhumane/arca/commit/01b26e8bdd566d4140562d295130d1c55fffd012))


### Bug fixes

* **arca-gui:** ask again after a wrong password ([#37](https://github.com/beyondhumane/arca/issues/37)) ([152f4be](https://github.com/beyondhumane/arca/commit/152f4beb75d54faff4dd9e6301b89bbe31bd48c3))
* **arca-zip:** honor thread limits in zstd streaming ([#10](https://github.com/beyondhumane/arca/issues/10)) ([20c86c7](https://github.com/beyondhumane/arca/commit/20c86c7959fae1c14d014b07a6c7357991fd66f0))
* **site:** let taps reach the page beneath the fixed header on mobile ([#6](https://github.com/beyondhumane/arca/issues/6)) ([6abb2f5](https://github.com/beyondhumane/arca/commit/6abb2f53d35e644afb08b5289ef0aeacdbeaa0cd))
* **site:** use a middle dot instead of an em dash in the home preview title ([#8](https://github.com/beyondhumane/arca/issues/8)) ([fbac63e](https://github.com/beyondhumane/arca/commit/fbac63e9dda126ef95ef74942791ddc8beae05f4))


### Documentation

* move design rationale to docs/plans and remove Claude outputs ([#7](https://github.com/beyondhumane/arca/issues/7)) ([ca1acc2](https://github.com/beyondhumane/arca/commit/ca1acc2897839cef73869ed32e3e8285eb8dd846))
