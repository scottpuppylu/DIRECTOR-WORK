# dw：7.0.0 的主程式（還在做，不是成品）

第 0 塊「底座」：四個平台的掛鉤都先到 `dw`，`dw` 把動作轉成同一種格式，再交給 6.2.0 的 Python 檢查判斷，答案原樣傳回。`dw` 自己還沒有任何規則；沒做的部分一律回「沒有意見」，不會寫成查過了。

## 指令

| 指令 | 做什麼 |
|---|---|
| `dw switch [--pack 資料夾]` | 把一版裝進 `DIRECTOR/dw/versions/<版本>/`，試跑過才換指標，掛鉤改成經過 `dw`。沒給 `--pack` 就用專案現在裝著的那一版 |
| `dw rollback` | 退回前一版，已經開著的對話也一起離開。`--off`：整個拿掉，設定還原（只能使用者自己在終端機跑） |
| `dw doctor [--repair]` | 每個檔對一次；加 `--repair` 就補回來 |
| `dw version` | 版本 |
| `dw hook --platform cld｜cdx｜agy｜dsh …` | 平台的掛鉤叫的，不用自己跑 |

換版只有「指標檔換一次」算數，中途斷掉就還是舊版。已經開著的對話用它開始時的版本做完。

## 壞掉的時候

`dw` 自己計時 3 秒（動作之前的檢查）。檢查沒有回答時：刪除、丟掉改動、推送、密碼檔、DW 自己的檔先停；其他照做，回 `[NOT_CHECKED]`，記在 `DIRECTOR/dw/not_checked.txt`，**不會說成檢查過**。

順序：現在這版 → 前一版 → `guard.cmd`／`guard.sh` 的短清單 → 平台自己的「掛鉤失敗就擋」。修復的那一行在 `DIRECTOR/dw/repair.txt`，什麼壞了都可以跑。

## 程式在哪裡

| 檔案 | 內容 |
|---|---|
| `platform.rs` | 四個平台的輸入和輸出格式 |
| `hook.rs` | 一次掛鉤：選版本、叫檢查、計時、沒回答時怎麼辦 |
| `store.rs` | 版本資料夾、指標、換版、補檔 |
| `wire.rs` | 平台設定：接上、還原 |
| `guard.rs` | 短清單、保護 `DIRECTOR/dw` |
| `rules.rs`、`facts.rs`、`say.rs` | 規則（還沒做）、紀錄、講給人看的話 |

## 檢查

```
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
python -I -X utf8 check/licences.py
python -I -X utf8 check/broken.py --dw target/release/dw --work 暫存資料夾
python -I -X utf8 check/killed.py --dw target/release/dw --work 暫存資料夾 --pack <6.2.0 的 cld>
python -I -X utf8 check/parity.py --dw target/release/dw --work 暫存資料夾 cld=<6.2.0 的 cld> cdx=… agy=… dsh=…
```

`parity.py`、`killed.py` 要平台版的 6.2.0，只在本機跑；其他的 GitHub 三個系統都跑。別人的套件和授權在 `NOTICE`。
