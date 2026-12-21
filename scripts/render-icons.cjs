// Optional artwork step only. The application and packaging use the checked-in PNGs.
// npm install --prefix target/icon-tools --no-save @resvg/resvg-js@2.6.2
// NODE_PATH=./target/icon-tools/node_modules node scripts/render-icons.cjs
const { readFileSync, writeFileSync } = require('node:fs');
const { Resvg } = require('@resvg/resvg-js');

const source = readFileSync('ui/brand.svg', 'utf8');
function render(svg, width, output) {
  const image = new Resvg(svg, { fitTo: { mode: 'width', value: width } }).render();
  writeFileSync(output, image.asPng());
}

// Increase the star's optical weight in the smallest Finder and toolbar slots.
const small = source.replace(
  /<g id="star" transform="[^"]*">/,
  '<g id="star" transform="translate(287 269) scale(1.07) translate(-310 -286)">',
);
if (small === source) throw new Error('Missing star transform in ui/brand.svg');
render(source, 1024, 'assets/app-icon.png');
render(small, 256, 'assets/logo.png');

// Windows supports a 256px PNG entry in the ICO container.
const png = readFileSync('assets/logo.png');
const header = Buffer.from([0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 22, 0, 0, 0]);
header.writeUInt32LE(png.length, 14);
writeFileSync('assets/icon.ico', Buffer.concat([header, png]));
