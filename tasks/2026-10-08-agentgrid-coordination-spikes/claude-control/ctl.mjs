// writes control.json: node ctl.mjs <workdir> <id> <action> [json-extra]
import fs from 'node:fs';
const [,, d, id, action, extra] = process.argv;
fs.writeFileSync(d+'/control.json', JSON.stringify({id, action, at: Date.now(), ...(extra?JSON.parse(extra):{})}));
