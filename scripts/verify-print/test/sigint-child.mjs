// sigint.test(cli.test.mjs)가 자식 프로세스로 띄우는 스크립트: 브라우저를 띄운 뒤 SIGINT를 받아도 느린 내리기가 끝까지 도는지 본다.
import fs from "node:fs";
import { withCleanup } from "../src/spawn.mjs";
import { openBrowser } from "../src/extract.mjs";

const marker = process.argv[2];
fs.writeFileSync(marker, "start\n");
await withCleanup(async (scope) => {
  scope.register(async () => {
    fs.appendFileSync(marker, "slow-stop begin\n");
    await new Promise((r) => setTimeout(r, 1500));
    fs.appendFileSync(marker, "slow-stop done\n");
  });
  const browser = await openBrowser("http://127.0.0.1:1");
  scope.register(() => browser.close());
  fs.appendFileSync(marker, "ready\n");
  await new Promise((r) => setTimeout(r, 30000));
  return 0;
});
