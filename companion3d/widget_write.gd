extends RefCounted

var pid := -1
var started := 0
var feedback := ""

func poll() -> void:
	if pid<0:
		return
	if OS.is_process_running(pid):
		if Time.get_ticks_msec()-started >= 10000:
			feedback="Settings helper is still busy. Other controls remain available."
		return
	feedback="" if OS.get_process_exit_code(pid)==0 else "Could not save. Check the settings file and retry."
	pid=-1

func change(folder: String, key: String, value: Variant) -> void:
	if pid>=0:
		feedback="Previous edit is still saving. Retry when it finishes."
		return
	if OS.get_name()!="Windows":
		# The standalone Godot development preview has no managed Windows host.
		feedback="" if _preview_change(folder,key,value) else "Could not save preview settings."
		return
	# All paths below are relative to the installed project, not its writable
	# bridge or a setting read from user JSON. No shell command is constructed.
	var root := ProjectSettings.globalize_path("res://").path_join("..").simplify_path()
	var host := root.path_join("ui/bin/Release/net48/ReflexCore.StudioHost.exe")
	if not FileAccess.file_exists(host):
		host=root.path_join("tools/bin/Release/net48/ReflexCore.StudioHost.exe")
	var args := PackedStringArray(["--companion-setting",key,str(value)])
	if not FileAccess.file_exists(host):
		host=OS.get_environment("SystemRoot").path_join("System32/WindowsPowerShell/v1.0/powershell.exe")
		var script := root.path_join("tools/Set-ReflexCompanionPreference.ps1")
		args=PackedStringArray(["-NoLogo","-NoProfile","-NonInteractive","-File",script,"-Key",key,"-Value",str(value)])
		if not FileAccess.file_exists(script) or not FileAccess.file_exists(host):
			feedback="Settings helper unavailable."
			return
	OS.set_environment("REFLEXCORE_COMPANION_DIRECTORY",folder)
	pid=OS.create_process(host,args,false)
	started=Time.get_ticks_msec()
	feedback="Saving settings…" if pid>=0 else "Could not start settings helper."

static func _preview_change(folder: String, key: String, value: Variant) -> bool:
	var path := folder.path_join("settings.json")
	var data := {}
	var existing := FileAccess.open(path,FileAccess.READ)
	if existing==null:
		if FileAccess.get_open_error()!=ERR_FILE_NOT_FOUND or DirAccess.dir_exists_absolute(path):
			return false
	else:
		if existing.get_length()>16384:
			return false
		var bytes := existing.get_buffer(existing.get_length())
		existing.close()
		var raw := bytes.get_string_from_utf8()
		if raw.to_utf8_buffer()!=bytes:
			return false
		var parser := JSON.new()
		if parser.parse(raw.trim_prefix("\uFEFF"))!=OK or not parser.data is Dictionary:
			return false
		data=parser.data
	data[key]=value
	var encoded := JSON.stringify(data).to_utf8_buffer()
	if encoded.size()>16384:
		return false
	var stage := path+"."+str(OS.get_process_id())+".next"
	var out := FileAccess.open(stage,FileAccess.WRITE)
	if out==null:
		return false
	var ok := out.store_buffer(encoded)
	out.close()
	if ok and DirAccess.rename_absolute(stage,path)==OK:
		return true
	DirAccess.remove_absolute(stage)
	return false
