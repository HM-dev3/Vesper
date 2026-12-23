const fs = require('fs');

const forbidden = [
  'hasibm.com',
  't.me/hasib_on',
  'x.com/hasib_on',
  'tiktok.com/@hasib_on',
  'github.com/HM-dev3',
  'instagram.com/hasib_on_',
  'facebook.com/share/19vHjuY2Ys',
  'vesper/version.json',
  '7056bbde78fed6360bfe019914defcd90a2c3c20f30369a78d1d8b7a2f153c88',
  'cc3a561d97f5be7cb0c3386edd818dab16a1f9db886128f07b2af6da4db972e5',
];

function printableRuns(buffer, minimum) {
  const runs = [];
  let start = -1;
  for (let index = 0; index <= buffer.length; index += 1) {
    const byte = index < buffer.length ? buffer[index] : 0;
    const printable = byte >= 0x20 && byte <= 0x7e;
    if (printable && start < 0) {
      start = index;
    } else if (!printable && start >= 0) {
      if (index - start >= minimum) {
        runs.push(buffer.toString('latin1', start, index));
      }
      start = -1;
    }
  }
  return runs;
}

let failures = 0;
for (const file of process.argv.slice(2)) {
  const buffer = fs.readFileSync(file);
  const found = forbidden.filter((needle) => buffer.includes(Buffer.from(needle, 'latin1')));
  const urls = printableRuns(buffer, 8).filter((run) => /https?:\/\//i.test(run));
  const vesperUrls = urls.filter((run) => /vesper|hasibm|hasib_on|HM-dev3/i.test(run));
  console.log(`== ${file}`);
  console.log(`   forbidden_plaintext: ${found.length ? found.join(', ') : 'none'}`);
  console.log(`   url_like_strings: ${urls.length} (vesper-related: ${vesperUrls.length})`);
  for (const sample of vesperUrls.slice(0, 5)) {
    console.log(`   sample: ${sample.slice(0, 160)}`);
  }
  if (found.length > 0 || vesperUrls.length > 0) {
    failures += 1;
  }
}
if (failures > 0) {
  process.exitCode = 1;
}
