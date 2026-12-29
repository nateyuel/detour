#!/bin/sh
# Downloads the Solomon (100 customers) and Homberger (200 customers) instances
# from SINTEF. They are not kept in the repository.
set -eu
cd "$(dirname "$0")"
base=https://www.sintef.no/globalassets/project/top/vrptw

fetch() {
  curl --fail --silent --show-error --location --max-time 180 --output "$2.zip" "$base/$1"
  mkdir -p "$2"
  unzip -oqj "$2.zip" -d "$2"
  rm "$2.zip"
}

fetch solomon/solomon-100.zip solomon
fetch homberger/200/homberger_200_customer_instances.zip homberger-200
