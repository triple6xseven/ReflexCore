extends SceneTree

# Pass a new temporary directory as the sole user argument. On Windows this
# exercises the real settings helper selected by the standalone renderer.
const Writer = preload("res://widget_write.gd")
var writer := Writer.new()

func _initialize() -> void:
	call_deferred("_test")

func _change(folder: String, key: String, value: Variant) -> bool:
	writer.change(folder,key,value)
	var deadline := Time.get_ticks_msec()+12000
	while writer.pid>=0 and Time.get_ticks_msec()<deadline:
		await create_timer(0.02).timeout
		writer.poll()
	return writer.pid<0 and writer.feedback.is_empty()

func _test() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size()!=1 or not args[0].is_absolute_path() or DirAccess.dir_exists_absolute(args[0]):
		quit(2)
		return
	var root_folder := args[0]
	if DirAccess.make_dir_absolute(root_folder)!=OK:
		quit(2)
		return
	var path := root_folder.path_join("settings.json")
	var passed := await _change(root_folder,"bubble",true)
	passed = passed and await _change(root_folder,"magic",false)
	var valid: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	passed = passed and valid is Dictionary and valid.get("bubble")==true and valid.get("magic")==false
	for invalid in ["{", "null", "[]","x".repeat(16385)]:
		if writer.pid>=0:
			break
		var file := FileAccess.open(path,FileAccess.WRITE)
		file.store_string(invalid)
		file.close()
		passed = passed and not await _change(root_folder,"bubble",false) and FileAccess.get_file_as_string(path)==invalid
	if writer.pid<0:
		DirAccess.remove_absolute(path)
		if FileAccess.file_exists(path+".lock"):
			DirAccess.remove_absolute(path+".lock") # Only this completed, owned fixture.
		passed = DirAccess.remove_absolute(root_folder)==OK and passed
	print("Renderer menu preference transport: ", "PASS" if passed else "FAIL")
	quit(0 if passed else 1)
