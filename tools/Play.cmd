@echo off
title Savage Wind Companion
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Launch Savage Wind.ps1"
if errorlevel 1 pause
