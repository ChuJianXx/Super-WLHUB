@echo off
chcp 65001 >nul
title Super WLHUB 全功能兼容测试
cd /d "%~dp0"
if not exist "%~dp0Super-WLHUB-FullWire.exe" (
  echo [错误] 缺少 Super-WLHUB-FullWire.exe，请先完整解压整个压缩包再运行，不要只拖出批处理。
  pause
  exit /b 1
)
Super-WLHUB-FullWire.exe
echo.
echo ============================================================
echo 请提交本次生成的 .json 和 .txt，帮助官方协议适配更多真实鼠标：
echo https://github.com/ChuJianXx/Super-WLHUB/issues/new?template=protocol-report.yml
echo 点击 New issue，标题写「协议回传：型号 / 有线或无线 / 固件版本」，
echo 将两个报告拖入正文或压缩后上传。不要上传密码等无关文件。
echo ============================================================
pause
