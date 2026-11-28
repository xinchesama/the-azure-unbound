import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

const [sourceMapPath, mode] = process.argv.slice(2);
if (!sourceMapPath || (mode && mode !== '--check')) {
  console.error('Usage: node tools/render_ui_inventory.mjs <source-map.json> [--check]');
  process.exit(2);
}

const source = JSON.parse(readFileSync(sourceMapPath, 'utf8'));
const output = new URL('../docs/generated/ui-inventory.md', import.meta.url);
const rows = source.generatedFiles.map(({ path, scope, editInstead }) =>
  `| \`${path}\` | ${scope} | \`${editInstead}\` |`
);

const markdown = [
  '# 经济界面生成物清单',
  '',
  '由 `tools/render_ui_inventory.mjs` 从总库源码映射生成。更新生成范围时先更新源码映射，再生成本页。',
  '',
  '| 文件 | 生成范围 | 生成器 |',
  '| --- | --- | --- |',
  ...rows,
  '',
  '[再生成与校验说明](../FRONTEND.md#更新生成物清单)',
  '',
].join('\n');

if (mode === '--check') {
  if (!existsSync(output) || readFileSync(output, 'utf8').replaceAll('\r\n', '\n') !== markdown) {
    console.error('Generated UI inventory differs from source-map.json.');
    process.exit(1);
  }
  console.log(`UI inventory matches source map (${rows.length} outputs).`);
} else {
  mkdirSync(new URL('.', output), { recursive: true });
  writeFileSync(output, markdown, 'utf8');
}
