#!/usr/bin/env bash
# Compares what Tuxgate reports with what the system itself says, and writes
# the result to a text file you can read and share.
#
# Read-only: it uses no sudo, changes nothing and sends nothing. The report
# it embeds is anonymised by Tuxgate.
#
# Usage: scripts/hardware-check.sh [output-file]

set -uo pipefail

out="${1:-tuxgate-hardware-check.txt}"
efi_guid="8be4df61-93ca-11d2-aa0d-00e098032b8c"

if ! command -v tuxgate > /dev/null; then
  echo "tuxgate is not installed" >&2
  exit 2
fi

config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/tuxgate"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/tuxgate"
config_existed=no; [ -e "$config_dir" ] && config_existed=yes
data_existed=no; [ -e "$data_dir" ] && data_existed=yes

if ! json="$(tuxgate doctor --json)"; then
  echo "tuxgate doctor failed" >&2
  exit 2
fi

# Prints one field ("status" or "value") of a finding of `tuxgate doctor --json`.
field() {
  awk -v id="$1" -v key="$2" '
    index($0, "\"id\": \"" id "\"") { found = 1; next }
    found && index($0, "\"id\": ") { exit }
    found && index($0, "\"" key "\": ") {
      line = $0
      sub(/^[^:]*: "/, "", line)
      sub(/",?[[:space:]]*$/, "", line)
      print line
      exit
    }' <<< "$json"
}

passed=0; failed=0; skipped=0; manual=0
note() {
  printf '%-7s %s\n' "$1" "$2" | tee -a "$out"
  case "$1" in
    PASS) passed=$((passed + 1)) ;;
    FAIL) failed=$((failed + 1)) ;;
    SKIP) skipped=$((skipped + 1)) ;;
    MANUAL) manual=$((manual + 1)) ;;
  esac
}
# same <what> <what the system says> <what tuxgate says>
same() {
  if [ "$2" = "$3" ]; then
    note PASS "$1: $3"
  else
    note FAIL "$1: the system says '$2', tuxgate says '$3'"
  fi
}

{
  echo "Tuxgate hardware check"
  echo "Date (UTC): $(date -u +%FT%TZ)"
  echo "Version: $(tuxgate --version)"
  echo
} > "$out"

# Kernel and distribution.
same "Kernel" "$(uname -r)" "$(field system.kernel value)"
pretty="$(. /etc/os-release 2> /dev/null && echo "${PRETTY_NAME:-${NAME:-}}")"
case "$(field system.distribution value)" in
  "$pretty"*) note PASS "Distribution: $(field system.distribution value)" ;;
  *) note FAIL "Distribution: os-release says '$pretty', tuxgate says '$(field system.distribution value)'" ;;
esac

# Secure Boot, read straight from the firmware variable.
sb_var="/sys/firmware/efi/efivars/SecureBoot-$efi_guid"
if [ ! -d /sys/firmware/efi ]; then
  same "Secure Boot (no UEFI)" "not_applicable" "$(field security.secure_boot status)"
elif [ -r "$sb_var" ]; then
  case "$(od -An -t u1 -j4 -N1 "$sb_var" | tr -d ' ')" in
    1) expected=enabled ;;
    0) expected=disabled ;;
    *) expected=unknown ;;
  esac
  same "Secure Boot" "$expected" "$(field security.secure_boot value)"
else
  same "Secure Boot (variable unreadable)" "unverifiable" "$(field security.secure_boot status)"
fi

# TPM.
tpm_file=/sys/class/tpm/tpm0/tpm_version_major
if [ -r "$tpm_file" ]; then
  case "$(cat "$tpm_file")" in
    2) same "TPM" "TPM 2.0" "$(field security.tpm value)" ;;
    1) same "TPM" "TPM 1.2" "$(field security.tpm value)" ;;
    *) note MANUAL "TPM: unexpected version '$(cat "$tpm_file")'; tuxgate says '$(field security.tpm value)'" ;;
  esac
elif [ -e /sys/class/tpm/tpm0 ]; then
  same "TPM (version not exposed)" "unverifiable" "$(field security.tpm status)"
else
  same "TPM (no device)" "not_detected" "$(field security.tpm status)"
fi

# IOMMU.
groups=0
[ -d /sys/kernel/iommu_groups ] && groups="$(find /sys/kernel/iommu_groups -mindepth 1 -maxdepth 1 | wc -l)"
if [ "$groups" -gt 0 ]; then
  reported="$(field security.iommu value | sed -n 's/^active, \([0-9]*\) groups.*/\1/p')"
  same "IOMMU groups" "$groups" "$reported"
else
  same "IOMMU (no group)" "not_detected" "$(field security.iommu status)"
fi

# Kernel lockdown.
if [ -r /sys/kernel/security/lockdown ]; then
  mode="$(sed -n 's/.*\[\(.*\)\].*/\1/p' /sys/kernel/security/lockdown)"
  same "Kernel lockdown" "$mode" "$(field security.lockdown value)"
else
  same "Kernel lockdown (not exposed)" "unverifiable" "$(field security.lockdown status)"
fi

# Graphics adapters.
if command -v lspci > /dev/null; then
  found_gpu=no
  while read -r ids; do
    found_gpu=yes
    if grep -qi "\[$ids\]" <<< "$json"; then
      note PASS "Graphics adapter $ids is reported"
    else
      note FAIL "Graphics adapter $ids is listed by lspci but not by tuxgate"
    fi
  done < <(lspci -nn | grep -Ei 'VGA|3D controller|Display controller' | grep -oE '\[[0-9a-f]{4}:[0-9a-f]{4}\]' | tr -d '[]')
  [ "$found_gpu" = no ] && note SKIP "Graphics adapter: lspci lists none"
else
  note SKIP "Graphics adapter: lspci is not installed (package pciutils)"
fi

# Windows.
windows_status="$(tuxgate windows detect --json | sed -n 's/^  "status": "\(.*\)",\{0,1\}$/\1/p' | head -n 1)"
if command -v efibootmgr > /dev/null && efibootmgr > /dev/null 2>&1; then
  if efibootmgr | grep -qi 'Windows Boot Manager'; then
    same "Windows (firmware has a Windows entry)" "detected" "$windows_status"
  elif [ "$windows_status" = detected ]; then
    note MANUAL "Windows: efibootmgr lists no Windows entry but tuxgate found Windows another way; check 'tuxgate windows detect'"
  else
    note PASS "Windows: no firmware entry, tuxgate says '$windows_status'"
  fi
else
  note SKIP "Windows: efibootmgr is not usable here; tuxgate says '$windows_status'"
fi

# Tuxgate must not have created anything.
created=no
[ "$config_existed" = no ] && [ -e "$config_dir" ] && created=yes
[ "$data_existed" = no ] && [ -e "$data_dir" ] && created=yes
if [ "$created" = no ]; then
  note PASS "No file was created in your home directory"
else
  note FAIL "A Tuxgate directory appeared in your home directory during a read-only run"
fi

boot_manager="$(field boot.manager value)"
if [ -n "$boot_manager" ]; then
  note MANUAL "Boot manager: tuxgate says '$boot_manager'. Is that the one you use?"
else
  note MANUAL "Boot manager: tuxgate could not identify it (status '$(field boot.manager status)'). Which one do you use?"
fi
note MANUAL "Read the reboot plan below. Are these the commands you would run by hand?"

{
  echo
  echo "Summary: $passed passed, $failed failed, $skipped skipped, $manual to check by hand"
  echo
  echo "===== tuxgate windows reboot --dry-run ====="
  tuxgate windows reboot --dry-run 2>&1
  echo
  echo "===== tuxgate report (anonymised) ====="
  tuxgate report --format text
} >> "$out"

echo
echo "Summary: $passed passed, $failed failed, $skipped skipped, $manual to check by hand"
echo "Written to $out. Read it before sharing it."
[ "$failed" -eq 0 ]
