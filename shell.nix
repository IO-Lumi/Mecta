{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  nativeBuildInputs = [
    pkgs.rustup
    pkgs.nsis
    pkgs.cmake
    pkgs.ninja
    pkgs.perl
    pkgs.pkg-config
    pkgs.pkgsCross.mingwW64.stdenv.cc
  ];
  buildInputs = [
    pkgs.pkgsCross.mingwW64.windows.pthreads
  ];

  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER =
    "x86_64-w64-mingw32-gcc";

  CC_x86_64_pc_windows_gnu =
    "x86_64-w64-mingw32-gcc";

  CXX_x86_64_pc_windows_gnu =
    "x86_64-w64-mingw32-g++";

  AR_x86_64_pc_windows_gnu =
    "x86_64-w64-mingw32-ar";
}